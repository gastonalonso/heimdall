//! Defensive JSONL record parsing. Unknown keys are ignored; dual-shaped fields tolerated.

use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct RawRecord {
    #[serde(rename = "type")]
    pub record_type: String,
    pub uuid: Option<String>,
    #[serde(rename = "parentUuid")]
    pub parent_uuid: Option<Value>,
    #[serde(rename = "sessionId")]
    pub session_id: Option<String>,
    pub timestamp: Option<String>,
    pub cwd: Option<String>,
    #[serde(rename = "gitBranch")]
    pub git_branch: Option<String>,
    #[serde(default)]
    pub message: Option<MessageEnvelope>,
    #[serde(default)]
    pub subtype: Option<String>,
    #[serde(rename = "isMeta")]
    pub is_meta: Option<bool>,
    #[serde(rename = "isCompactSummary")]
    pub is_compact_summary: Option<bool>,
    #[serde(rename = "promptId")]
    pub prompt_id: Option<String>,
    #[serde(rename = "aiTitle")]
    pub ai_title: Option<String>,
    #[serde(rename = "customTitle")]
    pub custom_title: Option<String>,
    #[serde(rename = "compactMetadata")]
    pub compact_metadata: Option<Value>,
    #[serde(default)]
    pub attachment: Option<Attachment>,
    #[serde(rename = "toolUseResult")]
    pub tool_use_result: Option<Value>,
    #[serde(default)]
    pub content: Option<Value>,
    #[serde(rename = "totalCostUSD")]
    pub total_cost_usd: Option<f64>,
    #[serde(rename = "hasUnknownModelCost")]
    pub has_unknown_model_cost: Option<bool>,
    #[serde(default, rename = "modelUsage")]
    pub model_usage: HashMap<String, ModelUsage>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ModelUsage {
    pub input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    pub thinking_tokens: Option<i64>,
    pub cache_read_input_tokens: Option<i64>,
    pub cache_creation_input_tokens: Option<i64>,
    pub cache_creation_ephemeral5m_input_tokens: Option<i64>,
    pub cache_creation_ephemeral1h_input_tokens: Option<i64>,
    pub web_search_requests: Option<i64>,
    #[serde(rename = "costUSD")]
    pub cost_usd: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct MessageEnvelope {
    pub id: Option<String>,
    pub role: Option<String>,
    pub model: Option<String>,
    #[serde(default)]
    pub content: Option<Value>,
    pub usage: Option<Usage>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Usage {
    pub input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    pub cache_read_input_tokens: Option<i64>,
    pub cache_creation_input_tokens: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Attachment {
    #[serde(rename = "type")]
    pub attachment_type: Option<String>,
    #[serde(default)]
    pub content: Option<Value>,
    pub name: Option<String>,
    pub skill: Option<String>,
}

pub fn parse_jsonl_lines(lines: &[String]) -> Vec<RawRecord> {
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        match serde_json::from_str::<RawRecord>(line) {
            Ok(r) => out.push(r),
            Err(_) => {
                // Best-effort: try Value and pull type only — skip garbage.
                continue;
            }
        }
    }
    out
}

/// Extract plain text from message.content (string or block list).
pub fn content_text(content: &Value) -> Option<String> {
    match content {
        Value::String(s) => Some(s.clone()),
        Value::Array(blocks) => {
            let mut parts = Vec::new();
            for b in blocks {
                if b.get("type").and_then(|t| t.as_str()) == Some("text") {
                    if let Some(t) = b.get("text").and_then(|t| t.as_str()) {
                        parts.push(t.to_string());
                    }
                }
            }
            if parts.is_empty() {
                None
            } else {
                Some(parts.join("\n"))
            }
        }
        _ => None,
    }
}

/// True when a user record is a tool_result envelope (not a human prompt).
pub fn is_tool_result(record: &RawRecord) -> bool {
    let Some(msg) = &record.message else {
        return record.tool_use_result.is_some();
    };
    match &msg.content {
        Some(Value::Array(blocks)) => blocks.iter().any(|b| {
            b.get("type").and_then(|t| t.as_str()) == Some("tool_result")
        }),
        _ => record.tool_use_result.is_some() && content_text(msg.content.as_ref().unwrap_or(&Value::Null)).is_none(),
    }
}

#[derive(Debug, Clone)]
pub struct ToolUseBlock {
    pub id: Option<String>,
    pub name: String,
    pub input: Value,
}

#[derive(Debug, Clone)]
pub struct ToolResultBlock {
    pub tool_use_id: String,
    pub is_error: bool,
    pub content_preview: String,
}

/// Tool use blocks from an assistant message.
pub fn tool_uses(content: &Value) -> Vec<ToolUseBlock> {
    let mut out = Vec::new();
    let Value::Array(blocks) = content else {
        return out;
    };
    for b in blocks {
        if b.get("type").and_then(|t| t.as_str()) != Some("tool_use") {
            continue;
        }
        let name = b
            .get("name")
            .and_then(|n| n.as_str())
            .unwrap_or("")
            .to_string();
        let id = b
            .get("id")
            .and_then(|n| n.as_str())
            .map(|s| s.to_string());
        let input = b.get("input").cloned().unwrap_or(Value::Null);
        out.push(ToolUseBlock { id, name, input });
    }
    out
}

/// `tool_result` blocks from a user tool-result record.
pub fn tool_results(record: &RawRecord) -> Vec<ToolResultBlock> {
    let mut out = Vec::new();
    let Some(msg) = &record.message else {
        return out;
    };
    let Some(Value::Array(blocks)) = &msg.content else {
        return out;
    };
    for b in blocks {
        if b.get("type").and_then(|t| t.as_str()) != Some("tool_result") {
            continue;
        }
        let Some(tool_use_id) = b.get("tool_use_id").and_then(|v| v.as_str()) else {
            continue;
        };
        let is_error = b.get("is_error").and_then(|v| v.as_bool()).unwrap_or(false);
        let content_preview = b
            .get("content")
            .map(|c| tool_result_content_preview(c))
            .unwrap_or_default();
        out.push(ToolResultBlock {
            tool_use_id: tool_use_id.to_string(),
            is_error,
            content_preview,
        });
    }
    out
}

fn tool_result_content_preview(content: &Value) -> String {
    match content {
        Value::String(s) => s.chars().take(240).collect(),
        Value::Array(parts) => {
            let mut text = String::new();
            for p in parts {
                if p.get("type").and_then(|t| t.as_str()) == Some("text") {
                    if let Some(t) = p.get("text").and_then(|t| t.as_str()) {
                        text.push_str(t);
                    }
                }
            }
            text.chars().take(240).collect()
        }
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_string_and_block_content() {
        let lines = vec![
            r#"{"type":"user","uuid":"a","message":{"content":"hi"}}"#.to_string(),
            r#"{"type":"user","uuid":"b","message":{"content":[{"type":"text","text":"yo"}]}}"#
                .to_string(),
            r#"{"type":"user","uuid":"c","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"ok"}]},"toolUseResult":{"stdout":"ok"}}"#
                .to_string(),
        ];
        let recs = parse_jsonl_lines(&lines);
        assert_eq!(recs.len(), 3);
        assert!(!is_tool_result(&recs[0]));
        assert!(!is_tool_result(&recs[1]));
        assert!(is_tool_result(&recs[2]));
    }

    #[test]
    fn tool_uses_keep_id_and_results_parse() {
        let assistant = serde_json::json!([
            {"type":"tool_use","id":"tu1","name":"Bash","input":{"command":"ls"}},
            {"type":"tool_use","id":"tu2","name":"Read","input":{"file_path":"/tmp/a"}}
        ]);
        let uses = tool_uses(&assistant);
        assert_eq!(uses.len(), 2);
        assert_eq!(uses[0].id.as_deref(), Some("tu1"));
        assert_eq!(uses[1].name, "Read");

        let lines = vec![r#"{"type":"user","uuid":"c","message":{"content":[{"type":"tool_result","tool_use_id":"tu1","is_error":true,"content":"fail"}]}}"#
            .to_string()];
        let recs = parse_jsonl_lines(&lines);
        let results = tool_results(&recs[0]);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].tool_use_id, "tu1");
        assert!(results[0].is_error);
    }
}
