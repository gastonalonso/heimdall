//! Resolves Claude Code transcript roots and Heimdall's durable store path.

use std::path::PathBuf;

/// Claude Code config root (`CLAUDE_CONFIG_DIR` or `~/.claude`).
pub fn claude_config_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("CLAUDE_CONFIG_DIR") {
        return PathBuf::from(dir);
    }
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".claude")
}

/// Session transcripts live at `~/.claude/projects/<mangled-cwd>/<session-uuid>.jsonl`.
pub fn claude_projects_dir() -> PathBuf {
    claude_config_dir().join("projects")
}

/// App data directory for the SQLite store.
///
/// - Linux: `~/.local/share/heimdall`
/// - macOS: `~/Library/Application Support/heimdall`
/// - Override: `HEIMDALL_DATA_DIR`
pub fn heimdall_data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("HEIMDALL_DATA_DIR") {
        return PathBuf::from(dir);
    }
    dirs::data_dir()
        .unwrap_or_else(|| {
            dirs::home_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".local")
                .join("share")
        })
        .join("heimdall")
}

pub fn database_path() -> PathBuf {
    heimdall_data_dir().join("heimdall.db")
}

/// True when `path` is a top-level session transcript (`…/projects/<slug>/<uuid>.jsonl`),
/// not a nested subagent/tool-result spill file.
pub fn is_session_transcript(path: &std::path::Path) -> bool {
    if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
        return false;
    }
    let Some(parent) = path.parent() else {
        return false;
    };
    let Some(grand) = parent.parent() else {
        return false;
    };
    grand.file_name().and_then(|n| n.to_str()) == Some("projects")
        || grand
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.ends_with("projects"))
            .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn detects_top_level_session_jsonl() {
        let p = Path::new("/home/u/.claude/projects/-home-u-app/aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee.jsonl");
        assert!(is_session_transcript(p));
    }

    #[test]
    fn rejects_subagent_jsonl() {
        let p = Path::new(
            "/home/u/.claude/projects/-home-u-app/aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee/subagents/agent-1.jsonl",
        );
        assert!(!is_session_transcript(p));
    }
}
