use super::*;

pub(super) fn audit_review_intent(
    hub: &Hub,
    checkpoint: &str,
    accepted: &[String],
    actor: &str,
) -> Result<u64, String> {
    let session = {
        let s = hub_lock(&hub.session).clone();
        if s.is_empty() {
            "default".to_string()
        } else {
            s
        }
    };
    let path = session_file(&hub.workspace, &session);
    let mut journal =
        ui_core::Journal::open(&path).map_err(|e| format!("写审计 intent 失败: {}", e))?;
    let event = journal
        .append(
            "review/intent",
            Json::obj(vec![
                ("actor", Json::from(actor)),
                ("checkpoint", Json::from(checkpoint)),
                (
                    "accepted",
                    Json::Arr(accepted.iter().map(|a| Json::from(a.as_str())).collect()),
                ),
            ]),
        )
        .map_err(|e| format!("写审计 intent 失败: {}", e))?;
    Ok(event.u64_at("seq").unwrap_or(0))
}

pub(super) fn audit_review_error(
    hub: &Hub,
    checkpoint: &str,
    error: &str,
    actor: &str,
    intent_seq: u64,
) -> Result<u64, String> {
    let session = {
        let s = hub_lock(&hub.session).clone();
        if s.is_empty() {
            "default".to_string()
        } else {
            s
        }
    };
    let path = session_file(&hub.workspace, &session);
    let mut journal =
        ui_core::Journal::open(&path).map_err(|e| format!("写审计 error 失败: {}", e))?;
    let event = journal
        .append(
            "review/error",
            Json::obj(vec![
                ("actor", Json::from(actor)),
                ("checkpoint", Json::from(checkpoint)),
                ("error", Json::from(error)),
                ("intentSeq", Json::from(intent_seq)),
            ]),
        )
        .map_err(|e| format!("写审计 error 失败: {}", e))?;
    Ok(event.u64_at("seq").unwrap_or(0))
}

pub(super) fn audit_review(
    hub: &Hub,
    checkpoint: &str,
    accepted: &[String],
    out: &Json,
    actor: &str,
    intent_seq: u64,
) -> Result<u64, String> {
    let session = {
        let s = hub_lock(&hub.session).clone();
        if s.is_empty() {
            "default".to_string()
        } else {
            s
        }
    };
    let path = session_file(&hub.workspace, &session);
    let mut journal =
        ui_core::Journal::open(&path).map_err(|e| format!("写审计日志失败: {}", e))?;
    let payload = Json::obj(vec![
        ("actor", Json::from(actor)),
        ("checkpoint", Json::from(checkpoint)),
        (
            "accepted",
            Json::Arr(accepted.iter().map(|a| Json::from(a.as_str())).collect()),
        ),
        ("written", Json::from(out.u64_at("written").unwrap_or(0))),
        ("removed", Json::from(out.u64_at("removed").unwrap_or(0))),
        ("backup", out.get("backup").cloned().unwrap_or(Json::Null)),
        ("intentSeq", Json::from(intent_seq)),
    ]);
    let event = journal
        .append("review/apply", payload)
        .map_err(|e| format!("写审计日志失败: {}", e))?;
    Ok(event.u64_at("seq").unwrap_or(0))
}

pub(super) fn review_history(hub: &Hub) -> Json {
    let session = {
        let s = hub_lock(&hub.session).clone();
        if s.is_empty() {
            "default".to_string()
        } else {
            s
        }
    };
    let path = session_file(&hub.workspace, &session);
    let Ok((events, _)) = ui_core::Journal::read(&path) else {
        return Json::Arr(Vec::new());
    };
    let mut rows: Vec<Json> = events
        .into_iter()
        .filter(|e| {
            matches!(
                e.str_at("kind"),
                Some("review/apply") | Some("review/revert")
            )
        })
        .map(|e| {
            Json::obj(vec![
                ("kind", Json::from(e.str_at("kind").unwrap_or(""))),
                ("ts", Json::from(e.u64_at("ts").unwrap_or(0))),
                (
                    "checkpoint",
                    Json::from(e.str_at("checkpoint").unwrap_or("")),
                ),
                ("path", Json::from(e.str_at("path").unwrap_or(""))),
                ("actor", Json::from(e.str_at("actor").unwrap_or(""))),
                ("written", Json::from(e.u64_at("written").unwrap_or(0))),
                ("removed", Json::from(e.u64_at("removed").unwrap_or(0))),
                ("action", Json::from(e.str_at("action").unwrap_or(""))),
            ])
        })
        .collect();
    rows.reverse();
    Json::Arr(rows)
}

pub(super) fn audit_revert_intent(
    hub: &Hub,
    checkpoint: &str,
    path: &str,
    actor: &str,
) -> Result<u64, String> {
    let session = {
        let s = hub_lock(&hub.session).clone();
        if s.is_empty() { "default".to_string() } else { s }
    };
    let journal_path = session_file(&hub.workspace, &session);
    let mut journal =
        ui_core::Journal::open(&journal_path).map_err(|e| format!("写审计日志失败: {}", e))?;
    let event = journal
        .append(
            "review/revert-intent",
            Json::obj(vec![
                ("actor", Json::from(actor)),
                ("checkpoint", Json::from(checkpoint)),
                ("path", Json::from(path)),
            ]),
        )
        .map_err(|e| format!("写审计日志失败: {}", e))?;
    Ok(event.u64_at("seq").unwrap_or(0))
}

pub(super) fn audit_revert(
    hub: &Hub,
    checkpoint: &str,
    path: &str,
    action: &str,
    actor: &str,
    intent_seq: u64,
) -> Result<u64, String> {
    let session = {
        let s = hub_lock(&hub.session).clone();
        if s.is_empty() {
            "default".to_string()
        } else {
            s
        }
    };
    let journal_path = session_file(&hub.workspace, &session);
    let mut journal =
        ui_core::Journal::open(&journal_path).map_err(|e| format!("写审计日志失败: {}", e))?;
    let event = journal
        .append(
            "review/revert",
            Json::obj(vec![
                ("actor", Json::from(actor)),
                ("checkpoint", Json::from(checkpoint)),
                ("path", Json::from(path)),
                ("action", Json::from(action)),
                ("intentSeq", Json::from(intent_seq)),
            ]),
        )
        .map_err(|e| format!("写审计日志失败: {}", e))?;
    Ok(event.u64_at("seq").unwrap_or(0))
}

/// revert 失败也要闭合 intent；否则 `ui review --pending` 永远看到孤儿。
pub(super) fn audit_revert_error(
    hub: &Hub,
    checkpoint: &str,
    path: &str,
    error: &str,
    actor: &str,
    intent_seq: u64,
) -> Result<u64, String> {
    let session = {
        let s = hub_lock(&hub.session).clone();
        if s.is_empty() { "default".to_string() } else { s }
    };
    let journal_path = session_file(&hub.workspace, &session);
    let mut journal =
        ui_core::Journal::open(&journal_path).map_err(|e| format!("写审计日志失败: {}", e))?;
    let event = journal
        .append(
            "review/revert-error",
            Json::obj(vec![
                ("actor", Json::from(actor)),
                ("checkpoint", Json::from(checkpoint)),
                ("path", Json::from(path)),
                ("error", Json::from(error)),
                ("intentSeq", Json::from(intent_seq)),
            ]),
        )
        .map_err(|e| format!("写审计日志失败: {}", e))?;
    Ok(event.u64_at("seq").unwrap_or(0))
}

pub(super) fn audit_export(hub: &Hub, since: Option<u64>, limit: Option<usize>) -> Result<Json, String> {
    let session = {
        let s = hub_lock(&hub.session).clone();
        if s.is_empty() {
            "default".to_string()
        } else {
            s
        }
    };
    let path = session_file(&hub.workspace, &session);
    let (mut events, corrupt) =
        ui_core::Journal::read(&path).map_err(|e| format!("读审计日志失败: {}", e))?;
    if corrupt.is_some() {
        return Err("审计日志损坏，拒绝导出".to_string());
    }
    let total = events.len() as u64;
    if let Some(since) = since {
        events.retain(|e| e.u64_at("seq").unwrap_or(0) >= since);
    }
    let cap = limit.map(|n| n.clamp(1, 10_000));
    if let Some(cap) = cap {
        events.truncate(cap);
    }
    let canonical = events
        .iter()
        .map(|e| e.to_compact())
        .collect::<Vec<_>>()
        .join("\n");
    let digest = ui_core::sha256::hex(canonical.as_bytes());
    let since_value = since.unwrap_or(0);
    let limit_value = cap.unwrap_or(0);
    let key_id = hub.audit_key_id.as_deref().unwrap_or("");
    let signed = format!(
        "ui-audit-v1\nsession={}\ntotal={}\ncount={}\nsince={}\nlimit={}\nkeyId={}\nsha256={}\n{}",
        session,
        total,
        events.len(),
        since_value,
        limit_value,
        key_id,
        digest,
        canonical
    );
    let hmac = hub.audit_hmac_key.as_deref().map(|key| {
        let bytes = ui_core::sha256::hmac_sha256(key.as_bytes(), signed.as_bytes());
        bytes
            .iter()
            .map(|b| format!("{:02x}", b))
            .collect::<String>()
    });
    Ok(Json::obj(vec![
        ("version", Json::from(1u64)),
        ("session", Json::from(session.as_str())),
        ("exportedAt", Json::from(ui_core::time::now_ms())),
        ("total", Json::from(total)),
        ("count", Json::from(events.len() as u64)),
        ("since", Json::from(since_value)),
        ("limit", Json::from(limit_value)),
        ("events", Json::Arr(events)),
        ("sha256", Json::from(digest.as_str())),
        ("hmacAlg", Json::from("HMAC-SHA256")),
        ("keyId", Json::from(key_id)),
        ("hmac", hmac.map(Json::from).unwrap_or(Json::Null)),
    ]))
}
