//! Turn parsed records into a session delta for the durable store.

use super::parse::{
    content_text, is_tool_result, tool_results, tool_uses, RawRecord, ToolUseBlock,
};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Bump when extract coverage changes so already-ingested sessions re-read JSONL.
/// Epoch 1: `cost-state` totals and per-model usage.
/// Epoch 2: general `tool` events + `assistant_message`.
/// Epoch 3: re-read so sessions that reached epoch 2 without persisted `cost-state`
/// (timeline/tool catch-up before cost landed, or cost PR never catch-up'd) pick up USD.
pub const EXTRACT_EPOCH: i64 = 3;

#[derive(Debug, Clone, Default)]
pub struct EventRow {
    pub uuid: Option<String>,
    pub event_type: String,
    pub timestamp: Option<String>,
    pub summary: String,
    pub detail_json: String,
}

#[derive(Debug, Clone, Default)]
pub struct TokenSample {
    pub message_id: String,
    pub timestamp: Option<String>,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_creation_tokens: i64,
    pub context_tokens: i64,
}

#[derive(Debug, Clone, Default)]
pub struct SessionDelta {
    pub session_id: String,
    pub project_slug: String,
    pub source_path: String,
    pub cwd: Option<String>,
    pub git_branch: Option<String>,
    pub model: Option<String>,
    pub ai_title: Option<String>,
    pub custom_title: Option<String>,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
    pub events: Vec<EventRow>,
    pub token_samples: Vec<TokenSample>,
    pub seen_uuids: Vec<String>,
    pub extract_epoch: i64,
    pub cost: Option<CostSnapshot>,
}

#[derive(Debug, Clone)]
pub struct CostSnapshot {
    pub total_cost_usd: f64,
    pub has_unknown_model_cost: bool,
    pub models: Vec<CostModelSnapshot>,
}

#[derive(Debug, Clone)]
pub struct CostModelSnapshot {
    pub model: String,
    pub cost_usd: f64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub thinking_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_creation_tokens: i64,
    pub cache_creation_5m_tokens: i64,
    pub cache_creation_1h_tokens: i64,
    pub web_search_requests: i64,
}

pub fn extract_session_delta(
    session_id: &str,
    project_slug: &str,
    path: &Path,
    records: &[RawRecord],
) -> SessionDelta {
    let mut delta = SessionDelta {
        session_id: session_id.to_string(),
        project_slug: project_slug.to_string(),
        source_path: path.display().to_string(),
        extract_epoch: EXTRACT_EPOCH,
        ..Default::default()
    };

    // First promptId wins for prompt grouping (resume rewrites stamp wrong ids).
    let mut prompt_first_uuid: HashMap<String, String> = HashMap::new();
    let mut counted_prompts: HashSet<String> = HashSet::new();
    // Token usage: one sample per message.id
    let mut seen_message_ids: HashSet<String> = HashSet::new();
    // Join tool_result envelopes to tool_use events by tool_use_id.
    let mut tool_event_index: HashMap<String, usize> = HashMap::new();

    for rec in records {
        if let Some(u) = &rec.uuid {
            delta.seen_uuids.push(u.clone());
        }
        if delta.cwd.is_none() {
            delta.cwd = rec.cwd.clone();
        }
        if delta.git_branch.is_none() {
            delta.git_branch = rec.git_branch.clone();
        }
        if let Some(ts) = &rec.timestamp {
            if delta.started_at.is_none() {
                delta.started_at = Some(ts.clone());
            }
            delta.ended_at = Some(ts.clone());
        }

        match rec.record_type.as_str() {
            "ai-title" => {
                if let Some(t) = &rec.ai_title {
                    delta.ai_title = Some(t.clone());
                    delta.events.push(EventRow {
                        uuid: rec.uuid.clone(),
                        event_type: "title".into(),
                        timestamp: rec.timestamp.clone(),
                        summary: t.clone(),
                        detail_json: json!({ "kind": "ai-title" }).to_string(),
                    });
                }
            }
            "custom-title" => {
                if let Some(t) = &rec.custom_title {
                    delta.custom_title = Some(t.clone());
                    delta.events.push(EventRow {
                        uuid: rec.uuid.clone(),
                        event_type: "title".into(),
                        timestamp: rec.timestamp.clone(),
                        summary: t.clone(),
                        detail_json: json!({ "kind": "custom-title" }).to_string(),
                    });
                }
            }
            "system" => {
                if rec.subtype.as_deref() == Some("compact_boundary") {
                    let summary = rec
                        .compact_metadata
                        .as_ref()
                        .and_then(|m| m.get("trigger").or_else(|| m.get("reason")))
                        .and_then(|v| v.as_str())
                        .unwrap_or("compaction")
                        .to_string();
                    delta.events.push(EventRow {
                        uuid: rec.uuid.clone(),
                        event_type: "compaction".into(),
                        timestamp: rec.timestamp.clone(),
                        summary,
                        detail_json: rec
                            .compact_metadata
                            .clone()
                            .unwrap_or(json!({}))
                            .to_string(),
                    });
                }
            }
            "attachment" => {
                let atype = rec
                    .attachment
                    .as_ref()
                    .and_then(|a| a.attachment_type.clone())
                    .unwrap_or_default();
                if atype == "instructions" || atype == "session_context" {
                    let text = rec
                        .attachment
                        .as_ref()
                        .and_then(|a| a.content.as_ref())
                        .and_then(content_text)
                        .or_else(|| {
                            rec.attachment
                                .as_ref()
                                .and_then(|a| a.content.as_ref())
                                .and_then(|c| c.as_str().map(|s| s.to_string()))
                        })
                        .unwrap_or_else(|| atype.clone());
                    let preview = truncate(&text, 240);
                    delta.events.push(EventRow {
                        uuid: rec.uuid.clone(),
                        event_type: "system_prompt".into(),
                        timestamp: rec.timestamp.clone(),
                        summary: preview,
                        detail_json: json!({ "attachment_type": atype }).to_string(),
                    });
                }
                if atype == "skill_mention" || atype == "skill_listing" {
                    let name = rec
                        .attachment
                        .as_ref()
                        .and_then(|a| a.name.clone().or(a.skill.clone()))
                        .unwrap_or_else(|| atype.clone());
                    delta.events.push(EventRow {
                        uuid: rec.uuid.clone(),
                        event_type: "skill".into(),
                        timestamp: rec.timestamp.clone(),
                        summary: name,
                        detail_json: json!({ "attachment_type": atype }).to_string(),
                    });
                }
            }
            "user" => {
                if rec.is_meta == Some(true) || rec.is_compact_summary == Some(true) {
                    continue;
                }
                if is_tool_result(rec) {
                    for tr in tool_results(rec) {
                        let patch = tool_result_patch(rec, &tr);
                        if let Some(idx) = tool_event_index.get(&tr.tool_use_id).copied() {
                            merge_tool_result(&mut delta.events[idx], &patch);
                        } else {
                            let mut row = EventRow {
                                uuid: Some(tr.tool_use_id.clone()),
                                event_type: "tool".into(),
                                timestamp: rec.timestamp.clone(),
                                summary: String::new(),
                                detail_json: json!({ "tool_use_id": tr.tool_use_id }).to_string(),
                            };
                            merge_tool_result(&mut row, &patch);
                            delta.events.push(row);
                        }
                    }
                    // Subagent completion metadata may live on toolUseResult.
                    if let Some(tur) = &rec.tool_use_result {
                        if let Some(agent_id) = tur.get("agentId").and_then(|v| v.as_str()) {
                            let desc = tur
                                .get("description")
                                .or_else(|| tur.get("agentType"))
                                .and_then(|v| v.as_str())
                                .unwrap_or(agent_id);
                            delta.events.push(EventRow {
                                uuid: rec.uuid.clone(),
                                event_type: "subagent".into(),
                                timestamp: rec.timestamp.clone(),
                                summary: desc.to_string(),
                                detail_json: json!({ "agentId": agent_id, "source": "toolUseResult" })
                                    .to_string(),
                            });
                        }
                    }
                    continue;
                }
                let Some(msg) = &rec.message else { continue };
                let Some(text) = msg.content.as_ref().and_then(content_text) else {
                    continue;
                };
                // Skip empty / harness-looking slash-command dumps when isMeta absent but empty.
                if text.trim().is_empty() {
                    continue;
                }

                // promptId grouping: count first record under a promptId only.
                if let Some(pid) = &rec.prompt_id {
                    prompt_first_uuid
                        .entry(pid.clone())
                        .or_insert_with(|| rec.uuid.clone().unwrap_or_default());
                    let first = prompt_first_uuid.get(pid).cloned().unwrap_or_default();
                    if let Some(u) = &rec.uuid {
                        if *u != first {
                            continue;
                        }
                    }
                    if !counted_prompts.insert(pid.clone()) {
                        continue;
                    }
                }

                delta.events.push(EventRow {
                    uuid: rec.uuid.clone(),
                    event_type: "user_prompt".into(),
                    timestamp: rec.timestamp.clone(),
                    summary: truncate(&text, 280),
                    detail_json: json!({ "promptId": rec.prompt_id }).to_string(),
                });
            }
            "assistant" => {
                if let Some(msg) = &rec.message {
                    if delta.model.is_none() {
                        delta.model = msg.model.clone();
                    }
                    if let (Some(mid), Some(usage)) = (&msg.id, &msg.usage) {
                        if seen_message_ids.insert(mid.clone()) {
                            let input = usage.input_tokens.unwrap_or(0);
                            let output = usage.output_tokens.unwrap_or(0);
                            let cache_read = usage.cache_read_input_tokens.unwrap_or(0);
                            let cache_creation = usage.cache_creation_input_tokens.unwrap_or(0);
                            let context = input + cache_read + cache_creation;
                            delta.token_samples.push(TokenSample {
                                message_id: mid.clone(),
                                timestamp: rec.timestamp.clone(),
                                input_tokens: input,
                                output_tokens: output,
                                cache_read_tokens: cache_read,
                                cache_creation_tokens: cache_creation,
                                context_tokens: context,
                            });
                            delta.events.push(EventRow {
                                uuid: rec.uuid.clone(),
                                event_type: "tokens".into(),
                                timestamp: rec.timestamp.clone(),
                                summary: format!(
                                    "in={input} out={output} ctx={context}"
                                ),
                                detail_json: json!({
                                    "message_id": mid,
                                    "input_tokens": input,
                                    "output_tokens": output,
                                    "cache_read_tokens": cache_read,
                                    "cache_creation_tokens": cache_creation,
                                    "context_tokens": context,
                                })
                                .to_string(),
                            });
                        }
                    }
                    if let Some(content) = &msg.content {
                        if let Some(text) = content_text(content) {
                            let trimmed = text.trim();
                            if !trimmed.is_empty() {
                                delta.events.push(EventRow {
                                    uuid: msg
                                        .id
                                        .as_ref()
                                        .or(rec.uuid.as_ref())
                                        .cloned(),
                                    event_type: "assistant_message".into(),
                                    timestamp: rec.timestamp.clone(),
                                    summary: truncate(trimmed, 280),
                                    detail_json: json!({
                                        "message_id": msg.id,
                                        "preview": truncate(trimmed, 520),
                                    })
                                    .to_string(),
                                });
                            }
                        }
                        for block in tool_uses(content) {
                            let lname = block.name.to_lowercase();
                            let dedup_uuid = tool_dedup_uuid(&block, rec.uuid.as_ref());
                            if lname == "skill" || lname == "skills" {
                                let skill_name = block
                                    .input
                                    .get("skill")
                                    .or_else(|| block.input.get("name"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or(&block.name);
                                delta.events.push(EventRow {
                                    uuid: dedup_uuid.clone(),
                                    event_type: "skill".into(),
                                    timestamp: rec.timestamp.clone(),
                                    summary: skill_name.to_string(),
                                    detail_json: skill_detail_json(&block),
                                });
                            }
                            if lname == "agent" || lname == "task" || lname == "tasktool" {
                                let desc = block
                                    .input
                                    .get("description")
                                    .or_else(|| block.input.get("subagent_type"))
                                    .or_else(|| block.input.get("prompt"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or(&block.name);
                                let agent_type = block
                                    .input
                                    .get("subagent_type")
                                    .or_else(|| block.input.get("agent_type"))
                                    .cloned()
                                    .unwrap_or(json!(null));
                                delta.events.push(EventRow {
                                    uuid: dedup_uuid.clone(),
                                    event_type: "subagent".into(),
                                    timestamp: rec.timestamp.clone(),
                                    summary: truncate(desc, 200),
                                    detail_json: json!({
                                        "tool_use_id": block.id,
                                        "tool": block.name,
                                        "subagent_type": agent_type,
                                    })
                                    .to_string(),
                                });
                            }
                            if !is_special_tool(&lname) {
                                let idx = delta.events.len();
                                let detail = general_tool_detail(&block);
                                let summary = format!(
                                    "{}: {}",
                                    block.name,
                                    summarize_tool_input(&block.name, &block.input)
                                );
                                delta.events.push(EventRow {
                                    uuid: dedup_uuid.or_else(|| block.id.clone()),
                                    event_type: "tool".into(),
                                    timestamp: rec.timestamp.clone(),
                                    summary: truncate(&summary, 280),
                                    detail_json: detail.to_string(),
                                });
                                if let Some(id) = block.id.clone() {
                                    tool_event_index.insert(id, idx);
                                }
                            }
                        }
                    }
                }
            }
            "cost-state" => {
                if let Some(total) = rec.total_cost_usd {
                    let mut models: Vec<CostModelSnapshot> = rec
                        .model_usage
                        .iter()
                        .map(|(model, usage)| CostModelSnapshot {
                            model: model.clone(),
                            cost_usd: usage.cost_usd.unwrap_or(0.0),
                            input_tokens: usage.input_tokens.unwrap_or(0),
                            output_tokens: usage.output_tokens.unwrap_or(0),
                            thinking_tokens: usage.thinking_tokens.unwrap_or(0),
                            cache_read_tokens: usage.cache_read_input_tokens.unwrap_or(0),
                            cache_creation_tokens: usage.cache_creation_input_tokens.unwrap_or(0),
                            cache_creation_5m_tokens: usage
                                .cache_creation_ephemeral5m_input_tokens
                                .unwrap_or(0),
                            cache_creation_1h_tokens: usage
                                .cache_creation_ephemeral1h_input_tokens
                                .unwrap_or(0),
                            web_search_requests: usage.web_search_requests.unwrap_or(0),
                        })
                        .collect();
                    models.sort_by(|a, b| {
                        b.cost_usd
                            .partial_cmp(&a.cost_usd)
                            .unwrap_or(std::cmp::Ordering::Equal)
                            .then_with(|| a.model.cmp(&b.model))
                    });
                    delta.cost = Some(CostSnapshot {
                        total_cost_usd: total,
                        has_unknown_model_cost: rec.has_unknown_model_cost.unwrap_or(false),
                        models,
                    });
                }
            }
            _ => {}
        }
    }

    delta
}

fn is_special_tool(lname: &str) -> bool {
    matches!(
        lname,
        "skill" | "skills" | "agent" | "task" | "tasktool"
    )
}

fn tool_dedup_uuid(block: &ToolUseBlock, record_uuid: Option<&String>) -> Option<String> {
    block
        .id
        .clone()
        .or_else(|| record_uuid.cloned())
}

fn skill_detail_json(block: &ToolUseBlock) -> String {
    let mut obj = serde_json::Map::new();
    if let Some(id) = &block.id {
        obj.insert("tool_use_id".into(), json!(id));
    }
    if let Value::Object(input) = &block.input {
        for (k, v) in input {
            obj.insert(k.clone(), v.clone());
        }
    }
    Value::Object(obj).to_string()
}

fn general_tool_detail(block: &ToolUseBlock) -> Value {
    json!({
        "name": block.name,
        "tool_use_id": block.id,
        "input": compact_tool_input(&block.name, &block.input),
    })
}

fn compact_tool_input(name: &str, input: &Value) -> Value {
    let lname = name.to_lowercase();
    let pick = |keys: &[&str]| {
        let mut obj = serde_json::Map::new();
        if let Value::Object(map) = input {
            for k in keys {
                if let Some(v) = map.get(*k) {
                    obj.insert((*k).to_string(), v.clone());
                }
            }
        }
        Value::Object(obj)
    };
    match lname.as_str() {
        "bash" => pick(&["command", "description"]),
        "read" | "write" | "edit" | "notebookedit" => {
            pick(&["file_path", "path", "notebook_path"])
        }
        "grep" => pick(&["pattern", "path", "glob"]),
        "glob" => pick(&["pattern", "path"]),
        "webfetch" => pick(&["url"]),
        _ => {
            if let Value::Object(map) = input {
                let mut obj = serde_json::Map::new();
                for (k, v) in map.iter().take(6) {
                    obj.insert(k.clone(), v.clone());
                }
                Value::Object(obj)
            } else {
                input.clone()
            }
        }
    }
}

fn summarize_tool_input(name: &str, input: &Value) -> String {
    let compact = compact_tool_input(name, input);
    if let Value::Object(ref map) = compact {
        for key in ["command", "file_path", "path", "pattern", "url", "description"] {
            if let Some(v) = map.get(key) {
                if let Some(s) = v.as_str() {
                    return truncate(s, 160);
                }
            }
        }
        if let Some((_, v)) = map.iter().next() {
            if let Some(s) = v.as_str() {
                return truncate(s, 160);
            }
        }
    }
    truncate(&compact.to_string(), 160)
}

fn tool_result_patch(rec: &RawRecord, tr: &super::parse::ToolResultBlock) -> Value {
    let mut patch = json!({
        "result_timestamp": rec.timestamp,
        "is_error": tr.is_error,
        "result_preview": tr.content_preview,
    });
    if let Some(tur) = &rec.tool_use_result {
        if tur.is_string() {
            if let Some(s) = tur.as_str() {
                patch["tool_use_result_preview"] = json!(truncate(s, 240));
            }
        } else if tur.is_object() {
            patch["tool_use_result"] = json!({
                "agentId": tur.get("agentId"),
                "interrupted": tur.get("interrupted"),
            });
            if let Some(stderr) = tur.get("stderr").and_then(|v| v.as_str()) {
                patch["stderr_preview"] = json!(truncate(stderr, 200));
            }
        }
    }
    patch
}

fn merge_tool_result(event: &mut EventRow, patch: &Value) {
    let mut detail = serde_json::from_str::<Value>(&event.detail_json).unwrap_or(json!({}));
    if let Value::Object(ref mut map) = detail {
        if let Value::Object(patch_map) = patch {
            for (k, v) in patch_map {
                map.insert(k.clone(), v.clone());
            }
        }
    }
    event.detail_json = detail.to_string();
    if let Some(preview) = patch.get("result_preview").and_then(|v| v.as_str()) {
        if !preview.is_empty() && patch.get("is_error").and_then(|v| v.as_bool()) == Some(true) {
            event.summary = format!("{} (error)", event.summary.trim_end_matches(" (error)"));
        }
    }
}

fn truncate(s: &str, max: usize) -> String {
    let mut t = s.chars().take(max).collect::<String>();
    if s.chars().count() > max {
        t.push('…');
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ingest::parse::parse_jsonl_lines;
    use serde_json::Value;
    use std::path::Path;

    #[test]
    fn extracts_metrics_from_fixture_shape() {
        let lines = vec![
            r#"{"type":"ai-title","aiTitle":"Demo session","uuid":"t0","sessionId":"s1"}"#.into(),
            r#"{"type":"attachment","uuid":"a1","timestamp":"2026-01-01T00:00:00Z","attachment":{"type":"instructions","content":"You are helpful."},"sessionId":"s1"}"#.into(),
            r#"{"type":"user","uuid":"u1","promptId":"p1","timestamp":"2026-01-01T00:00:01Z","cwd":"/tmp","sessionId":"s1","message":{"role":"user","content":"Use the planner skill"}}"#.into(),
            r#"{"type":"assistant","uuid":"m1","timestamp":"2026-01-01T00:00:02Z","sessionId":"s1","message":{"id":"msg_1","model":"claude-sonnet","content":[{"type":"tool_use","name":"Skill","input":{"skill":"planner"}}],"usage":{"input_tokens":100,"output_tokens":20,"cache_read_input_tokens":50,"cache_creation_input_tokens":10}}}"#.into(),
            r#"{"type":"assistant","uuid":"m2","timestamp":"2026-01-01T00:00:03Z","sessionId":"s1","message":{"id":"msg_1","model":"claude-sonnet","content":[{"type":"text","text":"ok"}],"usage":{"input_tokens":100,"output_tokens":20,"cache_read_input_tokens":50,"cache_creation_input_tokens":10}}}"#.into(),
            r#"{"type":"assistant","uuid":"m3","timestamp":"2026-01-01T00:00:04Z","sessionId":"s1","message":{"id":"msg_2","model":"claude-sonnet","content":[{"type":"tool_use","name":"Agent","input":{"description":"Explore repo","subagent_type":"Explore"}}],"usage":{"input_tokens":200,"output_tokens":30,"cache_read_input_tokens":80,"cache_creation_input_tokens":0}}}"#.into(),
            r#"{"type":"assistant","uuid":"m4","timestamp":"2026-01-01T00:00:04.100Z","sessionId":"s1","message":{"id":"msg_3","model":"claude-sonnet","content":[{"type":"tool_use","id":"toolu_bash","name":"Bash","input":{"command":"npm test"}},{"type":"tool_use","id":"toolu_read","name":"Read","input":{"file_path":"/tmp/x"}}]}}"#.into(),
            r#"{"type":"user","uuid":"m5","timestamp":"2026-01-01T00:00:04.500Z","sessionId":"s1","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_bash","content":"ok"}]}}"#.into(),
            r#"{"type":"user","uuid":"m6","timestamp":"2026-01-01T00:00:04.800Z","sessionId":"s1","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_read","is_error":true,"content":"ENOENT"}]}}"#.into(),
            r#"{"type":"system","subtype":"compact_boundary","uuid":"c1","timestamp":"2026-01-01T00:00:05Z","sessionId":"s1","compactMetadata":{"trigger":"auto"}}"#.into(),
        ];
        let recs = parse_jsonl_lines(&lines);
        let d = extract_session_delta("s1", "-tmp", Path::new("/tmp/s1.jsonl"), &recs);
        assert_eq!(d.ai_title.as_deref(), Some("Demo session"));
        assert_eq!(
            d.events
                .iter()
                .filter(|e| e.event_type == "user_prompt")
                .count(),
            1
        );
        assert_eq!(
            d.events
                .iter()
                .filter(|e| e.event_type == "skill")
                .count(),
            1
        );
        assert_eq!(
            d.events
                .iter()
                .filter(|e| e.event_type == "subagent")
                .count(),
            1
        );
        assert_eq!(
            d.events
                .iter()
                .filter(|e| e.event_type == "compaction")
                .count(),
            1
        );
        let tools: Vec<_> = d.events.iter().filter(|e| e.event_type == "tool").collect();
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0].uuid.as_deref(), Some("toolu_bash"));
        assert_eq!(tools[1].uuid.as_deref(), Some("toolu_read"));
        let bash_detail: Value = serde_json::from_str(&tools[0].detail_json).unwrap();
        assert_eq!(bash_detail.get("result_preview").and_then(|v| v.as_str()), Some("ok"));
        let read_detail: Value = serde_json::from_str(&tools[1].detail_json).unwrap();
        assert_eq!(read_detail.get("is_error").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(d.token_samples.len(), 2); // msg_1 once, msg_2 once
        assert_eq!(d.token_samples[0].context_tokens, 160);
        assert_eq!(
            d.events
                .iter()
                .filter(|e| e.event_type == "assistant_message")
                .count(),
            1
        );
        let assistant = d
            .events
            .iter()
            .find(|e| e.event_type == "assistant_message")
            .unwrap();
        assert_eq!(assistant.summary, "ok");
    }

    #[test]
    fn tool_result_only_delta_merges_into_existing_uuid() {
        use crate::ingest::parse::parse_jsonl_lines;
        use crate::store::Store;
        use tempfile::tempdir;

        let dir = tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).unwrap();
        let lines1 = vec![r#"{"type":"assistant","uuid":"a1","sessionId":"s2","timestamp":"2026-01-01T00:00:01Z","message":{"content":[{"type":"tool_use","id":"toolu_x","name":"Grep","input":{"pattern":"foo"}}]}}"#.to_string()];
        let d1 = extract_session_delta("s2", "-t", Path::new("/tmp/s2.jsonl"), &parse_jsonl_lines(&lines1));
        store.apply_delta(&d1, 100).unwrap();

        let lines2 = vec![r#"{"type":"user","uuid":"u1","sessionId":"s2","timestamp":"2026-01-01T00:00:02Z","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_x","content":"match"}]}}"#.to_string()];
        let d2 = extract_session_delta("s2", "-t", Path::new("/tmp/s2.jsonl"), &parse_jsonl_lines(&lines2));
        store.apply_delta(&d2, 200).unwrap();

        let detail = store.get_session_detail("s2").unwrap().unwrap();
        assert_eq!(detail.tools.len(), 1);
        let detail_json: Value = serde_json::from_str(&detail.tools[0].detail_json).unwrap();
        assert_eq!(
            detail_json.get("result_preview").and_then(|v| v.as_str()),
            Some("match")
        );
    }

    #[test]
    fn latest_cost_state_from_fixture_slice() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("cost-state-slice.jsonl");
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<String> = text.lines().map(|s| s.to_string()).collect();
        let recs = parse_jsonl_lines(&lines);
        assert_eq!(
            recs.iter()
                .filter(|r| r.record_type == "cost-state")
                .count(),
            2,
            "slice should keep both parent cost-state snapshots"
        );
        let d = extract_session_delta(
            "374523d6-7d6c-4da2-a5de-7d4de6d6f06b",
            "-slice",
            &path,
            &recs,
        );
        let cost = d.cost.expect("cost-state should not be dropped");
        assert!((cost.total_cost_usd - 516.9032497999988).abs() < 1e-9);
        assert!(!cost.has_unknown_model_cost);
        assert_eq!(
            cost.models
                .iter()
                .map(|m| m.model.as_str())
                .collect::<Vec<_>>(),
            vec!["claude-opus-5-5", "claude-fable-5-2", "claude-haiku-5-5"]
        );
        let opus = &cost.models[0];
        assert!((opus.cost_usd - 496.2219903999997).abs() < 1e-9);
        assert_eq!(opus.cache_read_tokens, 1_063_089_107);
        assert_eq!(opus.cache_creation_tokens, 38_957_964);
        assert_eq!(opus.cache_creation_5m_tokens, 35_811_665);
        assert_eq!(opus.cache_creation_1h_tokens, 3_146_299);
        let haiku = cost
            .models
            .iter()
            .find(|m| m.model == "claude-haiku-5-5")
            .unwrap();
        assert_eq!(haiku.cache_read_tokens, 0);
        assert!((haiku.cost_usd - 0.10347099999999991).abs() < 1e-9);
    }

    #[test]
    fn later_cost_state_overwrites_earlier() {
        let lines = vec![
            r#"{"type":"cost-state","totalCostUSD":1.25,"hasUnknownModelCost":false,"modelUsage":{"claude-haiku-5-5":{"costUSD":1.25,"inputTokens":10}}}"#.to_string(),
            r#"{"type":"cost-state","totalCostUSD":9.5,"hasUnknownModelCost":true,"modelUsage":{"claude-opus-5-5":{"costUSD":9.5,"inputTokens":20,"cacheReadInputTokens":3}}}"#.to_string(),
        ];
        let d = extract_session_delta(
            "s-cost",
            "-t",
            Path::new("/tmp/s.jsonl"),
            &parse_jsonl_lines(&lines),
        );
        let cost = d.cost.unwrap();
        assert_eq!(cost.total_cost_usd, 9.5);
        assert!(cost.has_unknown_model_cost);
        assert_eq!(cost.models.len(), 1);
        assert_eq!(cost.models[0].model, "claude-opus-5-5");
        assert_eq!(cost.models[0].cache_read_tokens, 3);
    }

    #[test]
    fn desktop_e2e_slice_emits_bash_and_read_tools() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("desktop-e2e-tools-slice.jsonl");
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<String> = text.lines().map(|s| s.to_string()).collect();
        let recs = parse_jsonl_lines(&lines);
        let d = extract_session_delta("slice", "-desktop", &path, &recs);
        let tools: Vec<_> = d
            .events
            .iter()
            .filter(|e| e.event_type == "tool")
            .map(|e| e.summary.as_str())
            .collect();
        assert!(
            tools.iter().any(|s| s.starts_with("Bash:")),
            "tools={tools:?}"
        );
        assert!(
            tools.iter().any(|s| s.starts_with("Read:")),
            "tools={tools:?}"
        );
        assert_eq!(
            d.events
                .iter()
                .filter(|e| e.event_type == "skill")
                .count(),
            1
        );
        assert!(tools.iter().all(|s| d.events.iter().any(|e| {
            e.event_type == "tool" && e.summary == *s && e.detail_json.contains("result_timestamp")
        })));
    }
}
