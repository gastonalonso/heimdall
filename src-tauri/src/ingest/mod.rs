//! Claude Code JSONL ingest: defensive parsing + metric extraction.

mod extract;
mod parse;

pub use extract::{extract_session_delta, CostSnapshot, SessionDelta, EXTRACT_EPOCH};
pub use parse::parse_jsonl_lines;

use crate::store::{Store, StoreError};
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum IngestError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("store: {0}")]
    Store(#[from] StoreError),
}

/// Append-safe ingest of one session transcript.
///
/// Tracks a byte offset of the last fully-consumed line. If the file shrinks
/// (rewrite / compaction artifact), re-reads from the start and upserts by uuid.
pub fn ingest_file(store: &Store, path: &Path) -> Result<(), IngestError> {
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };

    let session_id = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown")
        .to_string();

    let project_slug = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("unknown")
        .to_string();

    let mut offset = store.byte_offset(&session_id)?.unwrap_or(0);
    let len = meta.len();
    let stored_epoch = store.extract_epoch(&session_id)?.unwrap_or(0);
    // Only rewrite sessions that were already scanned under an older extractor.
    let extract_catchup = stored_epoch < EXTRACT_EPOCH && offset > 0;

    // Truncation / rewrite, or extract coverage changed: reset rows and re-read.
    if len < offset || extract_catchup {
        store.reset_session_content(&session_id)?;
        offset = 0;
    }

    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(offset))?;
    let mut reader = BufReader::new(file);

    let mut buf = String::new();
    let mut consumed = offset;
    let mut lines: Vec<String> = Vec::new();

    loop {
        buf.clear();
        let n = reader.read_line(&mut buf)?;
        if n == 0 {
            break;
        }
        // Incomplete trailing line (live append): leave for next pass.
        if !buf.ends_with('\n') {
            break;
        }
        consumed += n as u64;
        let trimmed = buf.trim_end_matches(['\r', '\n']).to_string();
        if !trimmed.is_empty() {
            lines.push(trimmed);
        }
    }

    if lines.is_empty() && offset == consumed {
        // Path/offset only — do not flip live or refresh last_ingested_at.
        store.touch_session_path(&session_id, path, &project_slug, consumed)?;
        return Ok(());
    }

    let records = parse_jsonl_lines(&lines);
    let delta = extract_session_delta(&session_id, &project_slug, path, &records);
    if extract_catchup {
        store.apply_delta_with_activity(&delta, consumed, false)?;
    } else {
        store.apply_delta(&delta, consumed)?;
    }
    Ok(())
}

/// Full scan of `projects/*/*.jsonl` (top-level only).
pub fn scan_all(store: &Store, projects_dir: &Path) -> Result<usize, IngestError> {
    if !projects_dir.exists() {
        return Ok(0);
    }
    let mut count = 0;
    for entry in walkdir::WalkDir::new(projects_dir)
        .min_depth(2)
        .max_depth(2)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
            continue;
        }
        ingest_file(store, path)?;
        count += 1;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use std::io::Write;
    use tempfile::tempdir;

    #[test]
    fn ingests_repo_fixture() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("t.db");
        let store = Store::open(&db).unwrap();
        let projects = dir.path().join("projects").join("-heimdall-fixtures");
        std::fs::create_dir_all(&projects).unwrap();
        let path = projects.join("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee.jsonl");
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("sample-session.jsonl");
        std::fs::copy(&fixture, &path).unwrap();
        ingest_file(&store, &path).unwrap();
        let detail = store
            .get_session_detail("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee")
            .unwrap()
            .expect("session");
        assert_eq!(detail.session.title, "Heimdall fixture walkthrough");
        assert_eq!(detail.user_prompts.len(), 2);
        assert!(!detail.skills.is_empty());
        assert!(!detail.subagents.is_empty());
        assert_eq!(detail.compactions.len(), 1);
        assert_eq!(detail.token_series.len(), 4);
        assert!(
            detail.tools.iter().any(|t| t.summary.contains("Bash")),
            "expected general tool events in fixture"
        );
    }

    #[test]
    fn append_safe_and_truncation() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("t.db");
        let store = Store::open(&db).unwrap();
        let projects = dir.path().join("projects").join("-home-demo");
        std::fs::create_dir_all(&projects).unwrap();
        let path = projects.join("11111111-1111-1111-1111-111111111111.jsonl");

        let mut f = File::create(&path).unwrap();
        writeln!(
            f,
            r#"{{"type":"user","uuid":"u1","sessionId":"11111111-1111-1111-1111-111111111111","timestamp":"2026-01-01T00:00:00.000Z","cwd":"/home/demo","message":{{"role":"user","content":"hello"}}}}"#
        )
        .unwrap();
        drop(f);

        ingest_file(&store, &path).unwrap();
        let s = store.get_session("11111111-1111-1111-1111-111111111111").unwrap().unwrap();
        assert_eq!(s.user_prompt_count, 1);

        // Append another prompt
        let mut f = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        writeln!(
            f,
            r#"{{"type":"user","uuid":"u2","sessionId":"11111111-1111-1111-1111-111111111111","timestamp":"2026-01-01T00:01:00.000Z","cwd":"/home/demo","message":{{"role":"user","content":"again"}}}}"#
        )
        .unwrap();
        drop(f);
        ingest_file(&store, &path).unwrap();
        let s = store.get_session("11111111-1111-1111-1111-111111111111").unwrap().unwrap();
        assert_eq!(s.user_prompt_count, 2);

        // Truncate / rewrite
        let mut f = File::create(&path).unwrap();
        writeln!(
            f,
            r#"{{"type":"user","uuid":"u1","sessionId":"11111111-1111-1111-1111-111111111111","timestamp":"2026-01-01T00:00:00.000Z","cwd":"/home/demo","message":{{"role":"user","content":"hello"}}}}"#
        )
        .unwrap();
        drop(f);
        ingest_file(&store, &path).unwrap();
        let s = store.get_session("11111111-1111-1111-1111-111111111111").unwrap().unwrap();
        assert_eq!(s.user_prompt_count, 1);
    }

    #[test]
    fn rescan_without_new_bytes_does_not_mark_live() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("t.db");
        let store = Store::open(&db).unwrap();
        let projects = dir.path().join("projects").join("-home-demo");
        std::fs::create_dir_all(&projects).unwrap();
        let sid = "22222222-2222-2222-2222-222222222222";
        let path = projects.join(format!("{sid}.jsonl"));

        let mut f = File::create(&path).unwrap();
        writeln!(
            f,
            r#"{{"type":"user","uuid":"u1","sessionId":"{sid}","timestamp":"2026-01-01T00:00:00.000Z","cwd":"/home/demo","message":{{"role":"user","content":"hello"}}}}"#
        )
        .unwrap();
        drop(f);

        ingest_file(&store, &path).unwrap();
        let s = store.get_session(sid).unwrap().unwrap();
        assert!(s.is_live);

        // Age the session stale without going through apply_delta (simulates History).
        {
            let conn = rusqlite::Connection::open(&db).unwrap();
            conn.execute(
                "UPDATE sessions SET is_live = 0, last_ingested_at = '2020-01-01 00:00:00' WHERE id = ?1",
                rusqlite::params![sid],
            )
            .unwrap();
        }
        assert!(!store.get_session(sid).unwrap().unwrap().is_live);

        // Rescan / re-ingest with no new lines must not revive.
        ingest_file(&store, &path).unwrap();
        let s = store.get_session(sid).unwrap().unwrap();
        assert!(!s.is_live);
        {
            let conn = rusqlite::Connection::open(&db).unwrap();
            let last: String = conn
                .query_row(
                    "SELECT last_ingested_at FROM sessions WHERE id = ?1",
                    rusqlite::params![sid],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(last, "2020-01-01 00:00:00");
        }

        // New bytes still mark live.
        let mut f = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        writeln!(
            f,
            r#"{{"type":"user","uuid":"u2","sessionId":"{sid}","timestamp":"2026-01-01T00:01:00.000Z","cwd":"/home/demo","message":{{"role":"user","content":"again"}}}}"#
        )
        .unwrap();
        drop(f);
        ingest_file(&store, &path).unwrap();
        let s = store.get_session(sid).unwrap().unwrap();
        assert!(s.is_live);
        assert_eq!(s.user_prompt_count, 2);
    }

    #[test]
    fn ingests_cost_state_from_fixture_slice() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("t.db");
        let store = Store::open(&db).unwrap();
        let projects = dir.path().join("projects").join("-heimdall-fixtures");
        std::fs::create_dir_all(&projects).unwrap();
        let sid = "374523d6-7d6c-4da2-a5de-7d4de6d6f06b";
        let path = projects.join(format!("{sid}.jsonl"));
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("cost-state-slice.jsonl");
        std::fs::copy(&fixture, &path).unwrap();
        ingest_file(&store, &path).unwrap();

        let detail = store.get_session_detail(sid).unwrap().unwrap();
        let total = detail.session.total_cost_usd.expect("totalCostUSD");
        assert!((total - 516.9032497999988).abs() < 1e-9);
        assert!(!detail.session.has_unknown_model_cost);
        assert_eq!(detail.model_costs.len(), 3);
        assert_eq!(detail.model_costs[0].model, "claude-opus-5-5");
        assert_eq!(detail.model_costs[0].cache_read_tokens, 1_063_089_107);
        assert_eq!(detail.model_costs[1].model, "claude-fable-5-2");
        assert!((detail.model_costs[1].cost_usd - 20.5777884).abs() < 1e-9);
        assert_eq!(detail.model_costs[2].model, "claude-haiku-5-5");
        assert_eq!(store.extract_epoch(sid).unwrap(), Some(EXTRACT_EPOCH));
    }

    #[test]
    fn stale_extract_epoch_reingests_cost_without_reviving() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("t.db");
        let store = Store::open(&db).unwrap();
        let projects = dir.path().join("projects").join("-heimdall-fixtures");
        std::fs::create_dir_all(&projects).unwrap();
        let sid = "374523d6-7d6c-4da2-a5de-7d4de6d6f06b";
        let path = projects.join(format!("{sid}.jsonl"));
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("cost-state-slice.jsonl");
        std::fs::copy(&fixture, &path).unwrap();
        ingest_file(&store, &path).unwrap();
        assert!(store
            .get_session_detail(sid)
            .unwrap()
            .unwrap()
            .session
            .total_cost_usd
            .is_some());

        {
            let conn = rusqlite::Connection::open(&db).unwrap();
            conn.execute(
                "DELETE FROM session_model_costs WHERE session_id = ?1",
                rusqlite::params![sid],
            )
            .unwrap();
            conn.execute(
                "UPDATE sessions SET extract_epoch = 0, is_live = 0, total_cost_usd = NULL,
                        last_ingested_at = '2020-01-01 00:00:00' WHERE id = ?1",
                rusqlite::params![sid],
            )
            .unwrap();
        }
        assert!(store
            .get_session_detail(sid)
            .unwrap()
            .unwrap()
            .session
            .total_cost_usd
            .is_none());

        ingest_file(&store, &path).unwrap();
        let detail = store.get_session_detail(sid).unwrap().unwrap();
        assert!(
            (detail.session.total_cost_usd.unwrap() - 516.9032497999988).abs() < 1e-9,
            "epoch catch-up should restore cost-state"
        );
        assert_eq!(detail.model_costs.len(), 3);
        let s = store.get_session(sid).unwrap().unwrap();
        assert!(!s.is_live, "extract catch-up must not mark History live");
        assert_eq!(store.extract_epoch(sid).unwrap(), Some(EXTRACT_EPOCH));
    }

    #[test]
    fn stale_extract_epoch_reingests_tools_without_reviving() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("t.db");
        let store = Store::open(&db).unwrap();
        let projects = dir.path().join("projects").join("-desktop");
        std::fs::create_dir_all(&projects).unwrap();
        let sid = "374523d6-7d6c-4da2-a5de-7d4de6d6f06b";
        let path = projects.join(format!("{sid}.jsonl"));
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("desktop-e2e-tools-slice.jsonl");
        std::fs::copy(&fixture, &path).unwrap();

        ingest_file(&store, &path).unwrap();
        let detail = store.get_session_detail(sid).unwrap().unwrap();
        assert!(
            detail.tools.len() >= 2,
            "fresh ingest should store Bash/Read tools, got {}",
            detail.tools.len()
        );

        {
            let conn = rusqlite::Connection::open(&db).unwrap();
            conn.execute(
                "DELETE FROM events WHERE session_id = ?1 AND event_type = 'tool'",
                rusqlite::params![sid],
            )
            .unwrap();
            conn.execute(
                "UPDATE sessions SET extract_epoch = 0, is_live = 0,
                        last_ingested_at = '2020-01-01 00:00:00' WHERE id = ?1",
                rusqlite::params![sid],
            )
            .unwrap();
        }
        assert!(store.get_session_detail(sid).unwrap().unwrap().tools.is_empty());

        ingest_file(&store, &path).unwrap();
        let detail = store.get_session_detail(sid).unwrap().unwrap();
        assert!(
            detail.tools.len() >= 2,
            "epoch catch-up should restore tools, got {}",
            detail.tools.len()
        );
        let s = store.get_session(sid).unwrap().unwrap();
        assert!(!s.is_live, "extract catch-up must not mark History live");
        assert_eq!(store.extract_epoch(sid).unwrap(), Some(EXTRACT_EPOCH));
    }

    /// Sessions stuck at epoch 2 with a full byte_offset and NULL cost must re-read
    /// once EXTRACT_EPOCH advances (plain Rescan is a no-op while epoch is current).
    #[test]
    fn epoch2_without_cost_catchup_restores_cost_state() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("t.db");
        let store = Store::open(&db).unwrap();
        let projects = dir.path().join("projects").join("-heimdall-fixtures");
        std::fs::create_dir_all(&projects).unwrap();
        let sid = "374523d6-7d6c-4da2-a5de-7d4de6d6f06b";
        let path = projects.join(format!("{sid}.jsonl"));
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("cost-state-slice.jsonl");
        std::fs::copy(&fixture, &path).unwrap();
        ingest_file(&store, &path).unwrap();
        assert!(store
            .get_session_detail(sid)
            .unwrap()
            .unwrap()
            .session
            .total_cost_usd
            .is_some());

        {
            let conn = rusqlite::Connection::open(&db).unwrap();
            conn.execute(
                "DELETE FROM session_model_costs WHERE session_id = ?1",
                rusqlite::params![sid],
            )
            .unwrap();
            // Simulate the production sticky state: epoch already "current enough"
            // that a same-epoch rescan skips the file, but cost was never written.
            conn.execute(
                "UPDATE sessions SET extract_epoch = 2, is_live = 0, total_cost_usd = NULL,
                        last_ingested_at = '2020-01-01 00:00:00' WHERE id = ?1",
                rusqlite::params![sid],
            )
            .unwrap();
        }
        assert!(store
            .get_session_detail(sid)
            .unwrap()
            .unwrap()
            .session
            .total_cost_usd
            .is_none());
        assert_eq!(store.extract_epoch(sid).unwrap(), Some(2));

        ingest_file(&store, &path).unwrap();
        let detail = store.get_session_detail(sid).unwrap().unwrap();
        assert!(
            (detail.session.total_cost_usd.unwrap() - 516.9032497999988).abs() < 1e-9,
            "epoch > 2 catch-up must restore cost-state for sticky epoch-2 rows"
        );
        assert_eq!(detail.model_costs.len(), 3);
        let s = store.get_session(sid).unwrap().unwrap();
        assert!(!s.is_live, "extract catch-up must not mark History live");
        assert_eq!(store.extract_epoch(sid).unwrap(), Some(EXTRACT_EPOCH));
    }

    #[test]
    fn ingest_full_desktop_fixture_cost() {
        let fixture = std::env::var("HEIMDALL_FULL_FIXTURE").unwrap_or_default();
        if fixture.is_empty() {
            return;
        }
        let fixture = Path::new(&fixture);
        assert!(fixture.exists(), "fixture missing: {}", fixture.display());
        let dir = tempdir().unwrap();
        let db = dir.path().join("t.db");
        let store = Store::open(&db).unwrap();
        let projects = dir
            .path()
            .join("projects")
            .join("-Users-galonso-Documents-desktop");
        std::fs::create_dir_all(&projects).unwrap();
        let sid = "374523d6-7d6c-4da2-a5de-7d4de6d6f06b";
        let path = projects.join(format!("{sid}.jsonl"));
        if std::fs::hard_link(fixture, &path).is_err() {
            std::fs::copy(fixture, &path).unwrap();
        }
        ingest_file(&store, &path).unwrap();
        let detail = store.get_session_detail(sid).unwrap().unwrap();
        assert!(
            (detail
                .session
                .total_cost_usd
                .expect("full fixture must persist totalCostUSD")
                - 516.9032497999988)
                .abs()
                < 1e-9
        );
        assert_eq!(detail.model_costs.len(), 3);
    }
}