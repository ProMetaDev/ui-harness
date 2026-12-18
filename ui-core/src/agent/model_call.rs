use super::*;

impl Agent {
    /// 把一次逻辑 model 调用（可能包含 repair 重试）的 usage 和估算合并。
    fn finish_model_response(
        &mut self,
        mut response: crate::model::ModelResponse,
        total_usage: u64,
        usage_seen: bool,
        estimated: u64,
    ) -> crate::model::ModelResponse {
        if usage_seen {
            response.usage_tokens = Some(total_usage);
        }
        self.last_model_estimated = estimated;
        response
    }

    /// 模型内部编排（fusion）产生的动态计划/审阅/升级事件，写进同一份 Journal，
    /// 同时走 Hooks，让 `/app` 在运行中就能看到，而不是刷新后从日志里找。
    fn flush_model_trace(&mut self, hooks: &mut dyn Hooks) -> Result<(), AgentError> {
        for (kind, payload) in self.model.take_trace() {
            let for_hook = payload.clone();
            self.log_event(&kind, payload)?;
            hooks.on_event(&Json::obj(vec![
                ("kind", Json::from(kind.as_str())),
                ("payload", for_hook),
            ]));
        }
        Ok(())
    }

    pub(super) fn call_model(
        &mut self,
        snapshot: &Snapshot,
        hooks: &mut dyn Hooks,
    ) -> Result<crate::model::ModelResponse, AgentError> {
        let mut repair_note: Option<String> = None;
        let mut attempts = 0usize;
        let mut total_usage = 0u64;
        let mut usage_seen = false;
        let mut estimated = snapshot.tokens as u64;
        let mut role_usage: Vec<(String, u64)> = Vec::new();
        loop {
            let response = match self.model.respond_stream(
                snapshot,
                repair_note.as_deref(),
                &self.active_cancel,
                &mut |delta| hooks.on_delta(delta),
            ) {
                Ok(r) => {
                    self.flush_model_trace(hooks)?;
                    r
                }
                Err(e) => {
                    // 失败前已经发生的子调用也要留下计划轨迹和用量，不能只写一个 error。
                    let _ = self.flush_model_trace(hooks);
                    let mut payload = Json::obj(vec![("error", Json::from(e.as_str()))]);
                    let pending = self.model.take_pending_usage().unwrap_or_default();
                    let pending_total: u64 = pending.iter().map(|(_, t)| *t).sum();
                    let total = total_usage.saturating_add(pending_total);
                    let mut rows = role_usage.clone();
                    for (role, tokens) in pending {
                        if let Some((_, sum)) = rows.iter_mut().find(|(r, _)| r == &role) {
                            *sum = sum.saturating_add(tokens);
                        } else {
                            rows.push((role, tokens));
                        }
                    }
                    if total > 0 {
                        payload.set("usageTokens", Json::from(total));
                        payload.set(
                            "usageByRole",
                            Json::Arr(
                                rows.iter()
                                    .map(|(role, tokens)| {
                                        Json::obj(vec![
                                            ("role", Json::from(role.as_str())),
                                            ("tokens", Json::from(*tokens)),
                                        ])
                                    })
                                    .collect(),
                            ),
                        );
                        // 修复轮次中已经成功的子调用也在这里补账。
                        self.budget.reconcile_tokens(self.last_model_estimated, total);
                        let rate = self.budget.limits.usd_per_mtok;
                        if rate > 0.0 {
                            let cost = total as f64 * rate / 1_000_000.0;
                            let _ = self.budget.charge(Dim::Usd, cost);
                        }
                    }
                    let _ = self.journal.append("model/error", payload);
                    return Err(AgentError::Model(e));
                }
            };

            if let Some(usage) = response.usage_tokens {
                total_usage = total_usage.saturating_add(usage);
                usage_seen = true;
            }
            // 协议修复会重试；角色用量也要跨尝试累加，否则失败尝试里的
            // planner/executor 成本会从 usageByRole 中消失。
            if let Some(rows) = response.usage_by_role.as_ref() {
                for (role, tokens) in rows {
                    if let Some((_, total)) = role_usage.iter_mut().find(|(r, _)| r == role) {
                        *total = total.saturating_add(*tokens);
                    } else {
                        role_usage.push((role.clone(), *tokens));
                    }
                }
            }

            let broken: Vec<&ToolCall> = response
                .tool_calls
                .iter()
                .filter(|c| c.parse_error.is_some())
                .collect();

            // 适配器发现「整条回复不是协议 JSON」时，和参数坏掉同等对待：
            // 先要求重写，而不是把散文当成最终答案。
            if let Some(err) = response.protocol_error.clone() {
                attempts += 1;
                self.log_event(
                    "model/repair",
                    Json::obj(vec![
                        ("attempt", Json::from(attempts)),
                        ("tool", Json::from("(protocol)")),
                        ("error", Json::from(err.as_str())),
                        ("raw", Json::from(response.content.as_str())),
                        (
                            "usage",
                            response.usage_tokens.map(Json::from).unwrap_or(Json::Null),
                        ),
                        ("estimatedTokens", Json::from(estimated)),
                    ]),
                )?;
                if attempts > self.max_repairs {
                    return Err(AgentError::Model(format!("协议错误重试次数用尽：{}", err)));
                }
                let note = format!(
                    "你上一条输出不是约定的 JSON 对象（{}）。请只输出一个 JSON 对象：\
                     {{\"content\": \"给用户看的话\", \"toolCalls\": [{{\"name\": \"工具名\", \"args\": {{}}}}]}}。",
                    err
                );
                let extra = snapshot.tokens as u64 + crate::budget::estimate_tokens(&note);
                if let Err(e) = self.budget.charge(Dim::Tokens, extra as f64) {
                    return Err(AgentError::Budget(e));
                }
                estimated = estimated.saturating_add(extra);
                self.history.push(Message::note(note.clone()));
                repair_note = Some(note);
                continue;
            }

            if broken.is_empty() {
                let mut out =
                    self.finish_model_response(response, total_usage, usage_seen, estimated);
                if !role_usage.is_empty() {
                    out.usage_by_role = Some(role_usage);
                }
                return Ok(out);
            }

            let error = broken[0].parse_error.clone().unwrap_or_default();
            attempts += 1;
            self.log_event(
                "model/repair",
                Json::obj(vec![
                    ("attempt", Json::from(attempts)),
                    ("tool", Json::from(broken[0].name.as_str())),
                    ("error", Json::from(error.as_str())),
                    ("raw", Json::from(broken[0].raw.clone().unwrap_or_default())),
                    (
                        "usage",
                        response.usage_tokens.map(Json::from).unwrap_or(Json::Null),
                    ),
                    ("estimatedTokens", Json::from(estimated)),
                ]),
            )?;

            if attempts > self.max_repairs {
                // 不能让“永远输出坏 JSON”的模型以一条散文回复结束并 exit 0。
                return Err(AgentError::Model(format!(
                    "工具参数 JSON 修复次数用尽：{}",
                    error
                )));
            }
            let note = format!(
                "上一个工具调用的参数不是合法 JSON（{}）。请重新输出完整、合法的 JSON 参数，不要截断。",
                error
            );
            let extra = snapshot.tokens as u64 + crate::budget::estimate_tokens(&note);
            if let Err(e) = self.budget.charge(Dim::Tokens, extra as f64) {
                return Err(AgentError::Budget(e));
            }
            estimated = estimated.saturating_add(extra);
            self.history.push(Message::note(note.clone()));
            repair_note = Some(note);
        }
    }
}
