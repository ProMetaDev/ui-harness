use super::*;

#[derive(Default)]
pub(super) struct WebHooks {
    pub(super) hub: Arc<Hub>,
    /// 当前任务 ID：用户正文在 Journal 落账后随事件一起展示。
    pub(super) task_id: String,
    /// `ui serve --yes`：自动批准，不再等浏览器（脚本/演示用）
    pub(super) auto_yes: bool,
    /// 当前回复是否已发布固定提示；不缓存增量原文。
    pub(super) delta_notice_sent: bool,
}

impl WebHooks {
    /// 首个模型增量发布固定提示；同一回复的后续增量不重复发布。
    fn publish_delta_notice(&mut self) {
        if self.delta_notice_sent {
            return;
        }
        self.delta_notice_sent = true;
        self.hub.push(Json::obj(vec![
            ("type", Json::from("delta")),
            ("text", Json::from(DELTA_SAFE_NOTICE)),
        ]));
    }

    /// 事件边界结束当前预览；下一条回复可以重新显示固定提示。
    pub(super) fn flush_pending_delta(&mut self) {
        self.delta_notice_sent = false;
    }

    /// 最终 assistant 事件是权威文本；临时提示不能抢在它前面重放一遍。
    fn discard_pending_delta(&mut self) {
        self.delta_notice_sent = false;
    }
}

impl Hooks for WebHooks {
    fn on_user(&mut self, text: &str) {
        self.hub.push(Json::obj(vec![
            ("type", Json::from("user")),
            ("taskId", Json::from(self.task_id.as_str())),
            ("text", Json::from(text)),
        ]));
    }

    fn on_delta(&mut self, text: &str) {
        if !text.is_empty() {
            self.publish_delta_notice();
        }
    }

    fn on_assistant(&mut self, text: &str) {
        self.discard_pending_delta();
        self.hub.push_assistant(text);
    }

    fn on_snapshot(&mut self, snapshot: &Snapshot) {
        self.flush_pending_delta();
        // 右栏「当前步」的数据源：分段 + 计价，和 journal 同一处产生。
        self.hub.push(Json::obj(vec![
            ("type", Json::from("snapshot")),
            ("id", Json::from(snapshot.id.as_str())),
            ("tokens", Json::from(snapshot.tokens)),
            ("bytes", Json::from(snapshot.bytes)),
            (
                "sections",
                Json::Arr(
                    snapshot
                        .sections
                        .iter()
                        .map(|s| {
                            Json::obj(vec![
                                ("id", Json::from(s.id)),
                                ("owner", Json::from(s.owner)),
                                ("tokens", Json::from(s.tokens)),
                                ("bytes", Json::from(s.bytes)),
                            ])
                        })
                        .collect(),
                ),
            ),
        ]));
    }

    fn on_decision(&mut self, call_id: &str, tool: &str, decision: Decision, reason: &str) {
        self.flush_pending_delta();
        self.hub.push(Json::obj(vec![
            ("type", Json::from("decision")),
            ("callId", Json::from(call_id)),
            ("tool", Json::from(tool)),
            ("decision", Json::from(decision.name())),
            ("reason", Json::from(reason)),
        ]));
    }

    fn on_tool(&mut self, name: &str, _args: &Json, result: &ToolResult) {
        self.flush_pending_delta();
        let _serial = hub_lock(&self.hub.redaction_lock);
        // 完整输出单独存：列表里只发摘要，点开时再按 id 取。摘要从已经
        // 过门的全文派生，不再把同一份原始正文送进共享流第二次。
        let (id, safe_text, safe_name, stream_hits) = self.hub.store_tool_redacted(name, result);
        // 失败时优先展示已经过门的错误摘要；stdout 仍完整保存在 tools 全文里。
        // 不能直接读 result.error，那会绕过 Journal/Hub 共用的脱敏流。
        let detail = tool_summary_from_safe_text(&safe_text, result.ok);
        let mut event = Json::obj(vec![
            ("type", Json::from("tool")),
            ("name", Json::from(safe_name.as_str())),
            ("ok", Json::Bool(result.ok)),
            ("detail", Json::from(detail)),
            ("id", Json::from(id)),
        ]);
        if let Some(step) = result.meta.get("step").cloned() {
            event.set("step", step);
        }
        // 结构字段只做静态检测；name/detail 已经是共享流的安全输出。
        let static_hits = ui_core::secrets::redact_json(&mut event);
        let redacted = stream_hits + static_hits;
        self.hub.push_redacted(event, redacted);
    }

    fn on_budget(&mut self, tokens: u64, calls: u64) {
        self.flush_pending_delta();
        self.hub.push(Json::obj(vec![
            ("type", Json::from("budget")),
            ("tokens", Json::from(tokens)),
            ("calls", Json::from(calls)),
        ]));
    }

    /// 通用钩子：把内核写的**具名事件**（memory/used、effect/observed…）推给页面。
    ///
    /// 有了它，以后新增事件子类型不需要再往 Hooks trait 上加回调。
    /// 只推 `kind` 与 `payload`，不带 seq/hash——页面要的是"发生了什么"，
    /// 链的完整性由 `ui verify` 负责。
    fn on_event(&mut self, event: &Json) {
        self.flush_pending_delta();
        let kind = match event.str_at("kind") {
            Some(k) => k.to_string(),
            None => return,
        };
        self.hub.push(Json::obj(vec![
            ("type", Json::from("journal")),
            ("kind", Json::from(kind)),
            (
                "payload",
                event.get("payload").cloned().unwrap_or(Json::Null),
            ),
        ]));
    }

    fn on_compact(&mut self, before: u64, after: u64, dropped: usize) {
        self.flush_pending_delta();
        self.hub.push(Json::obj(vec![
            ("type", Json::from("compact")),
            ("before", Json::from(before)),
            ("after", Json::from(after)),
            ("dropped", Json::from(dropped)),
        ]));
    }

    fn on_approval(&mut self, req: &ApprovalRequest) -> ApprovalResponse {
        self.flush_pending_delta();
        if self.auto_yes {
            self.hub.push(Json::obj(vec![
                ("type", Json::from("approved")),
                ("verdict", Json::from("auto")),
                ("scope", Json::from(ApprovalScope::Once.name())),
                ("approvalId", Json::from(req.approval_id.as_str())),
                ("callId", Json::from(req.call_id.as_str())),
                // 页面和日志说同一件事：这笔是 `--yes` 替人批的。
                ("via", Json::from("auto")),
            ]));
            // `--yes` 是命令行替人点的批准：日志里必须留下 via=auto，
            // 否则这份轨迹看上去像有人逐条看过现场。
            return ApprovalResponse::allow_once().via("auto");
        }
        let (tx, rx) = channel::<ApprovalResponse>();
        *self.hub.approval.lock().unwrap() = Some(PendingApproval {
            approval_id: req.approval_id.clone(),
            call_id: req.call_id.clone(),
            tx,
        });
        self.hub.push(Json::obj(vec![
            ("type", Json::from("approval")),
            ("approvalId", Json::from(req.approval_id.as_str())),
            ("callId", Json::from(req.call_id.as_str())),
            ("tool", Json::from(req.tool.as_str())),
            (
                "effects",
                Json::Arr(
                    req.effects
                        .iter()
                        .map(|e| Json::from(e.describe()))
                        .collect(),
                ),
            ),
            ("args", Json::from(req.args.to_pretty())),
            ("reason", Json::from(req.reason.as_str())),
        ]));
        // 浏览器不回答就按拒绝处理；「停止」也要能打断这个等待，否则按钮没反应。
        let started = std::time::Instant::now();
        loop {
            match rx.recv_timeout(std::time::Duration::from_millis(200)) {
                Ok(response) => {
                    let mut done = Json::obj(vec![
                        ("type", Json::from("approved")),
                        ("verdict", Json::from(response.decision.name())),
                        ("scope", Json::from(response.scope.name())),
                        ("approvalId", Json::from(req.approval_id.as_str())),
                        ("callId", Json::from(req.call_id.as_str())),
                    ]);
                    // 页面显示的"已拒绝"有可能是我们没听懂那句话：和日志一样，
                    // 代答要当场说清是谁替人做的决定，不能只留在 JSONL 里。
                    if let Some(via) = response.via {
                        done.set("via", Json::from(via));
                    }
                    self.hub.push(done);
                    return response;
                }
                // 接收端被 hub 丢弃（取消或超时清理），没人要这个答案了
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    let verdict = if self.hub.active_cancelled() {
                        "cancelled"
                    } else {
                        "stale"
                    };
                    self.push_end(verdict, req);
                    // 账本要分得清"没人回答了"和"有人说了不"：前者是取消/失效，
                    // 后者是决定。两者都记成 deny 会让复盘把卡顿读成否决。
                    return ApprovalResponse::deny().via(verdict);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    if self.hub.active_cancelled() {
                        self.hub.clear_approval();
                        self.push_end("cancelled", req);
                        return ApprovalResponse::deny().via("cancelled");
                    }
                    if started.elapsed().as_secs() > 300 {
                        self.hub.clear_approval();
                        self.push_end("timeout", req);
                        return ApprovalResponse::deny().via("timeout");
                    }
                }
            }
        }
    }
}

/// 收尾事件不属于 `Hooks` 契约，单独放一个 impl。
impl WebHooks {
    /// 审批没有正常收到回答时的收尾事件（cancelled / timeout / stale）。
    fn push_end(&self, verdict: &str, req: &ApprovalRequest) {
        self.hub.push(Json::obj(vec![
            ("type", Json::from("approved")),
            ("verdict", Json::from(verdict)),
            ("approvalId", Json::from(req.approval_id.as_str())),
            ("callId", Json::from(req.call_id.as_str())),
        ]));
    }
}
