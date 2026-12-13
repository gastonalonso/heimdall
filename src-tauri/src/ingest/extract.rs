//! Turn parsed records into a session delta for the durable store.

use super::parse::{content_text, is_tool_result, tool_uses, RawRecord};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::path::Path;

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
        ..Default::default()
    };

    // First promptId wins for prompt grouping (resume rewrites stamp wrong ids).
    let mut prompt_first_uuid: HashMap<String, String> = HashMap::new();
    let mut counted_prompts: HashSet<String> = HashSet::new();
    // Token usage: one sample per message.id
    let mut seen_message_ids: HashSet<String> = HashSet::new();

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
                        for (name, input) in tool_uses(content) {
                            let lname = name.to_lowercase();
                            if lname == "skill" || lname == "skills" {
                                let skill_name = input
                                    .get("skill")
                                    .or_else(|| input.get("name"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or(&name);
                                delta.events.push(EventRow {
                                    uuid: rec.uuid.clone(),
                                    event_type: "skill".into(),
                                    timestamp: rec.timestamp.clone(),
                                    summary: skill_name.to_string(),
                                    detail_json: input.to_string(),
                                });
                            }
                            if lname == "agent" || lname == "task" || lname == "tasktool" {
                                let desc = input
                                    .get("description")
                                    .or_else(|| input.get("subagent_type"))
                                    .or_else(|| input.get("prompt"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or(&name);
                                let agent_type = input
                                    .get("subagent_type")
                                    .or_else(|| input.get("agent_type"))
                                    .cloned()
                                    .unwrap_or(json!(null));
                                delta.events.push(EventRow {
                                    uuid: rec.uuid.clone(),
                                    event_type: "subagent".into(),
                                    timestamp: rec.timestamp.clone(),
                                    summary: truncate(desc, 200),
                                    detail_json: json!({
                                        "tool": name,
                                        "subagent_type": agent_type,
                                    })
                                    .to_string(),
                                });
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    delta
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
        assert_eq!(d.token_samples.len(), 2); // msg_1 once, msg_2 once
        assert_eq!(d.token_samples[0].context_tokens, 160);
    }
}
