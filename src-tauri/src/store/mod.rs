//! SQLite durable store for ingested Claude Code sessions.

mod schema;

use crate::ingest::SessionDelta;
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    pub id: String,
    pub project_slug: String,
    pub cwd: Option<String>,
    pub title: String,
    pub model: Option<String>,
    pub git_branch: Option<String>,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
    pub is_live: bool,
    pub user_prompt_count: i64,
    pub skill_count: i64,
    pub subagent_count: i64,
    pub compaction_count: i64,
    pub total_input_tokens: i64,
    pub total_output_tokens: i64,
    pub total_cache_read_tokens: i64,
    pub total_cache_creation_tokens: i64,
    pub total_cost_usd: Option<f64>,
    pub has_unknown_model_cost: bool,
    pub source_path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionEvent {
    pub id: i64,
    pub session_id: String,
    pub event_type: String,
    pub timestamp: Option<String>,
    pub summary: String,
    pub detail_json: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenPoint {
    pub timestamp: Option<String>,
    pub message_id: String,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_creation_tokens: i64,
    pub context_tokens: i64,
    pub cumulative_output: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelCost {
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionDetail {
    pub session: SessionSummary,
    pub events: Vec<SessionEvent>,
    pub token_series: Vec<TokenPoint>,
    pub model_costs: Vec<ModelCost>,
    pub system_prompts: Vec<SessionEvent>,
    pub user_prompts: Vec<SessionEvent>,
    pub skills: Vec<SessionEvent>,
    pub subagents: Vec<SessionEvent>,
    pub compactions: Vec<SessionEvent>,
    pub tools: Vec<SessionEvent>,
    pub assistant_messages: Vec<SessionEvent>,
}

#[derive(Clone)]
pub struct Store {
    conn: Arc<Mutex<Connection>>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")?;
        schema::migrate(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn extract_epoch(&self, session_id: &str) -> Result<Option<i64>, StoreError> {
        let conn = self.conn.lock();
        let v: Option<i64> = conn
            .query_row(
                "SELECT extract_epoch FROM sessions WHERE id = ?1",
                params![session_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(v)
    }

    pub fn byte_offset(&self, session_id: &str) -> Result<Option<u64>, StoreError> {
        let conn = self.conn.lock();
        let v: Option<i64> = conn
            .query_row(
                "SELECT byte_offset FROM sessions WHERE id = ?1",
                params![session_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(v.map(|x| x as u64))
    }

    /// Ensure a session row exists / refresh `source_path` + `byte_offset` without
    /// treating the visit as activity. Rescan/watcher no-new-bytes paths must not
    /// flip `is_live` or refresh `last_ingested_at` (that would revive History).
    pub fn touch_session_path(
        &self,
        session_id: &str,
        path: &Path,
        project_slug: &str,
        offset: u64,
    ) -> Result<(), StoreError> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO sessions (id, project_slug, source_path, byte_offset, is_live)
             VALUES (?1, ?2, ?3, ?4, 0)
             ON CONFLICT(id) DO UPDATE SET
               source_path = excluded.source_path,
               byte_offset = excluded.byte_offset",
            params![session_id, project_slug, path.display().to_string(), offset as i64],
        )?;
        Ok(())
    }

    pub fn apply_delta(&self, delta: &SessionDelta, byte_offset: u64) -> Result<(), StoreError> {
        self.apply_delta_with_activity(delta, byte_offset, true)
    }

    /// Persist a session delta. When `touch_live` is false (extract-epoch catch-up),
    /// preserve `is_live` / `last_ingested_at` so History sessions are not revived.
    pub fn apply_delta_with_activity(
        &self,
        delta: &SessionDelta,
        byte_offset: u64,
        touch_live: bool,
    ) -> Result<(), StoreError> {
        let conn = self.conn.lock();
        let tx = conn.unchecked_transaction()?;
        let live_flag: i64 = if touch_live { 1 } else { 0 };
        let epoch = delta.extract_epoch;

        // Filter events/tokens to uuids / message ids not yet stored when offset > 0.
        // On full re-read (offset rewind handled by caller resetting file), we upsert.

        tx.execute(
            "INSERT INTO sessions (
                id, project_slug, cwd, title, custom_title, ai_title, source_path,
                started_at, ended_at, last_ingested_at, byte_offset, is_live, model, git_branch,
                extract_epoch
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, datetime('now'), ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT(id) DO UPDATE SET
               project_slug = excluded.project_slug,
               cwd = COALESCE(excluded.cwd, sessions.cwd),
               custom_title = COALESCE(excluded.custom_title, sessions.custom_title),
               ai_title = COALESCE(excluded.ai_title, sessions.ai_title),
               title = CASE
                 WHEN excluded.custom_title IS NOT NULL THEN excluded.custom_title
                 WHEN excluded.ai_title IS NOT NULL THEN excluded.ai_title
                 ELSE sessions.title
               END,
               source_path = excluded.source_path,
               started_at = COALESCE(sessions.started_at, excluded.started_at),
               ended_at = COALESCE(excluded.ended_at, sessions.ended_at),
               last_ingested_at = CASE
                 WHEN ?11 = 1 THEN excluded.last_ingested_at
                 ELSE sessions.last_ingested_at
               END,
               byte_offset = excluded.byte_offset,
               is_live = CASE
                 WHEN ?11 = 1 THEN 1
                 ELSE sessions.is_live
               END,
               model = COALESCE(excluded.model, sessions.model),
               git_branch = COALESCE(excluded.git_branch, sessions.git_branch),
               extract_epoch = excluded.extract_epoch",
            params![
                delta.session_id,
                delta.project_slug,
                delta.cwd,
                delta
                    .custom_title
                    .clone()
                    .or_else(|| delta.ai_title.clone())
                    .unwrap_or_else(|| short_id(&delta.session_id)),
                delta.custom_title,
                delta.ai_title,
                delta.source_path,
                delta.started_at,
                delta.ended_at,
                byte_offset as i64,
                live_flag,
                delta.model,
                delta.git_branch,
                epoch,
            ],
        )?;

        if let Some(cost) = &delta.cost {
            persist_cost(&tx, &delta.session_id, cost)?;
        }

        for uuid in &delta.seen_uuids {
            tx.execute(
                "INSERT OR IGNORE INTO ingested_uuids (session_id, uuid) VALUES (?1, ?2)",
                params![delta.session_id, uuid],
            )?;
        }

        for ev in &delta.events {
            // Dedup: uuid+event_type for most rows; tool rows use tool_use_id as uuid and merge results.
            if let Some(uuid) = &ev.uuid {
                if ev.event_type == "tool" {
                    let existing: Option<(i64, String, String, Option<String>)> = tx
                        .query_row(
                            "SELECT id, summary, detail_json, timestamp FROM events
                             WHERE session_id = ?1 AND uuid = ?2 AND event_type = 'tool'",
                            params![delta.session_id, uuid],
                            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                        )
                        .optional()?;
                    if let Some((row_id, summary, detail_json, ts)) = existing {
                        let merged = merge_detail_json(&detail_json, &ev.detail_json);
                        let new_summary = if ev.summary.is_empty() {
                            summary
                        } else {
                            ev.summary.clone()
                        };
                        let new_ts = ev.timestamp.clone().or(ts);
                        tx.execute(
                            "UPDATE events SET summary = ?1, detail_json = ?2, timestamp = ?3 WHERE id = ?4",
                            params![new_summary, merged, new_ts, row_id],
                        )?;
                        continue;
                    }
                } else {
                    let already: bool = tx
                        .query_row(
                            "SELECT 1 FROM events WHERE session_id = ?1 AND uuid = ?2 AND event_type = ?3",
                            params![delta.session_id, uuid, ev.event_type],
                            |_| Ok(true),
                        )
                        .optional()?
                        .unwrap_or(false);
                    if already {
                        continue;
                    }
                }
                tx.execute(
                    "INSERT INTO events (session_id, uuid, event_type, timestamp, summary, detail_json)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        delta.session_id,
                        uuid,
                        ev.event_type,
                        ev.timestamp,
                        ev.summary,
                        ev.detail_json
                    ],
                )?;
            } else {
                tx.execute(
                    "INSERT INTO events (session_id, uuid, event_type, timestamp, summary, detail_json)
                     VALUES (?1, NULL, ?2, ?3, ?4, ?5)",
                    params![
                        delta.session_id,
                        ev.event_type,
                        ev.timestamp,
                        ev.summary,
                        ev.detail_json
                    ],
                )?;
            }
        }

        for sample in &delta.token_samples {
            tx.execute(
                "INSERT INTO token_samples (
                    session_id, message_id, timestamp, input_tokens, output_tokens,
                    cache_read_tokens, cache_creation_tokens, context_tokens
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(session_id, message_id) DO UPDATE SET
                   timestamp = COALESCE(excluded.timestamp, token_samples.timestamp),
                   input_tokens = excluded.input_tokens,
                   output_tokens = excluded.output_tokens,
                   cache_read_tokens = excluded.cache_read_tokens,
                   cache_creation_tokens = excluded.cache_creation_tokens,
                   context_tokens = excluded.context_tokens",
                params![
                    delta.session_id,
                    sample.message_id,
                    sample.timestamp,
                    sample.input_tokens,
                    sample.output_tokens,
                    sample.cache_read_tokens,
                    sample.cache_creation_tokens,
                    sample.context_tokens
                ],
            )?;
        }

        // If this was a full re-ingest (caller reset offset to 0 and rewrote file),
        // prune events whose uuids are no longer present — only when re-scan empties then refills.
        // Simpler approach: when byte_offset was reset by ingest (file shrink), ingest_file
        // re-reads all lines; we need to clear and rebuild. Detect via a flag: if the first
        // apply after shrink, delete prior rows. We pass this by checking whether offset
        // before apply would have been higher — handled in ingest by deleting when len < offset.
        // Here: recompute aggregates from tables.

        refresh_aggregates(&tx, &delta.session_id)?;
        tx.commit()?;
        Ok(())
    }

    /// Clear session-derived rows before a full re-ingest after truncation.
    pub fn reset_session_content(&self, session_id: &str) -> Result<(), StoreError> {
        let conn = self.conn.lock();
        conn.execute("DELETE FROM events WHERE session_id = ?1", params![session_id])?;
        conn.execute(
            "DELETE FROM token_samples WHERE session_id = ?1",
            params![session_id],
        )?;
        conn.execute(
            "DELETE FROM ingested_uuids WHERE session_id = ?1",
            params![session_id],
        )?;
        conn.execute(
            "DELETE FROM session_model_costs WHERE session_id = ?1",
            params![session_id],
        )?;
        conn.execute(
            "UPDATE sessions SET total_cost_usd = NULL, has_unknown_model_cost = 0 WHERE id = ?1",
            params![session_id],
        )?;
        Ok(())
    }

    pub fn mark_stale_sessions(&self, live_minutes: i64) -> Result<(), StoreError> {
        let conn = self.conn.lock();
        let modifier = format!("-{live_minutes} minutes");
        conn.execute(
            "UPDATE sessions SET is_live = 0
             WHERE is_live = 1
               AND (last_ingested_at IS NULL
                    OR last_ingested_at < datetime('now', ?1))",
            params![modifier],
        )?;
        Ok(())
    }

    pub fn list_sessions(&self) -> Result<Vec<SessionSummary>, StoreError> {
        self.mark_stale_sessions(30)?;
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id, project_slug, cwd, title, model, git_branch, started_at, ended_at,
                    is_live, user_prompt_count, skill_count, subagent_count, compaction_count,
                    total_input_tokens, total_output_tokens, total_cache_read_tokens,
                    total_cache_creation_tokens, source_path, total_cost_usd, has_unknown_model_cost
             FROM sessions
             ORDER BY is_live DESC,
                      COALESCE(last_ingested_at, ended_at, started_at) DESC,
                      COALESCE(ended_at, started_at) DESC",
        )?;
        let rows = stmt
            .query_map([], session_summary_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn get_session(&self, id: &str) -> Result<Option<SessionSummary>, StoreError> {
        let conn = self.conn.lock();
        let row = conn
            .query_row(
                "SELECT id, project_slug, cwd, title, model, git_branch, started_at, ended_at,
                        is_live, user_prompt_count, skill_count, subagent_count, compaction_count,
                        total_input_tokens, total_output_tokens, total_cache_read_tokens,
                        total_cache_creation_tokens, source_path, total_cost_usd, has_unknown_model_cost
                 FROM sessions WHERE id = ?1",
                params![id],
                session_summary_from_row,
            )
            .optional()?;
        Ok(row)
    }

    pub fn get_session_detail(&self, id: &str) -> Result<Option<SessionDetail>, StoreError> {
        let Some(session) = self.get_session(id)? else {
            return Ok(None);
        };
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id, session_id, event_type, timestamp, summary, detail_json
             FROM events WHERE session_id = ?1
             ORDER BY COALESCE(timestamp, ''), id",
        )?;
        let events: Vec<SessionEvent> = stmt
            .query_map(params![id], |r| {
                Ok(SessionEvent {
                    id: r.get(0)?,
                    session_id: r.get(1)?,
                    event_type: r.get(2)?,
                    timestamp: r.get(3)?,
                    summary: r.get(4)?,
                    detail_json: r.get(5)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut tstmt = conn.prepare(
            "SELECT timestamp, message_id, input_tokens, output_tokens, cache_read_tokens,
                    cache_creation_tokens, context_tokens
             FROM token_samples WHERE session_id = ?1
             ORDER BY COALESCE(timestamp, ''), id",
        )?;
        let mut cumulative = 0i64;
        let token_series: Vec<TokenPoint> = tstmt
            .query_map(params![id], |r| {
                let output: i64 = r.get(3)?;
                Ok((
                    r.get::<_, Option<String>>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    output,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .map(|(ts, mid, input, output, cr, cc, ctx)| {
                cumulative += output;
                TokenPoint {
                    timestamp: ts,
                    message_id: mid,
                    input_tokens: input,
                    output_tokens: output,
                    cache_read_tokens: cr,
                    cache_creation_tokens: cc,
                    context_tokens: ctx,
                    cumulative_output: cumulative,
                }
            })
            .collect();

        let mut cstmt = conn.prepare(
            "SELECT model, cost_usd, input_tokens, output_tokens, thinking_tokens,
                    cache_read_tokens, cache_creation_tokens, cache_creation_5m_tokens,
                    cache_creation_1h_tokens, web_search_requests
             FROM session_model_costs WHERE session_id = ?1
             ORDER BY cost_usd DESC, model",
        )?;
        let model_costs: Vec<ModelCost> = cstmt
            .query_map(params![id], |r| {
                Ok(ModelCost {
                    model: r.get(0)?,
                    cost_usd: r.get(1)?,
                    input_tokens: r.get(2)?,
                    output_tokens: r.get(3)?,
                    thinking_tokens: r.get(4)?,
                    cache_read_tokens: r.get(5)?,
                    cache_creation_tokens: r.get(6)?,
                    cache_creation_5m_tokens: r.get(7)?,
                    cache_creation_1h_tokens: r.get(8)?,
                    web_search_requests: r.get(9)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let filter = |t: &str| {
            events
                .iter()
                .filter(|e| e.event_type == t)
                .cloned()
                .collect::<Vec<_>>()
        };

        Ok(Some(SessionDetail {
            session,
            system_prompts: filter("system_prompt"),
            user_prompts: filter("user_prompt"),
            skills: filter("skill"),
            subagents: filter("subagent"),
            compactions: filter("compaction"),
            tools: filter("tool"),
            assistant_messages: filter("assistant_message"),
            events,
            token_series,
            model_costs,
        }))
    }
}

fn session_summary_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<SessionSummary> {
    Ok(SessionSummary {
        id: r.get(0)?,
        project_slug: r.get(1)?,
        cwd: r.get(2)?,
        title: r.get(3)?,
        model: r.get(4)?,
        git_branch: r.get(5)?,
        started_at: r.get(6)?,
        ended_at: r.get(7)?,
        is_live: r.get::<_, i64>(8)? != 0,
        user_prompt_count: r.get(9)?,
        skill_count: r.get(10)?,
        subagent_count: r.get(11)?,
        compaction_count: r.get(12)?,
        total_input_tokens: r.get(13)?,
        total_output_tokens: r.get(14)?,
        total_cache_read_tokens: r.get(15)?,
        total_cache_creation_tokens: r.get(16)?,
        source_path: r.get(17)?,
        total_cost_usd: r.get(18)?,
        has_unknown_model_cost: r.get::<_, i64>(19)? != 0,
    })
}

fn persist_cost(
    tx: &rusqlite::Transaction<'_>,
    session_id: &str,
    cost: &crate::ingest::CostSnapshot,
) -> Result<(), StoreError> {
    tx.execute(
        "UPDATE sessions SET total_cost_usd = ?1, has_unknown_model_cost = ?2 WHERE id = ?3",
        params![
            cost.total_cost_usd,
            if cost.has_unknown_model_cost { 1 } else { 0 },
            session_id
        ],
    )?;
    tx.execute(
        "DELETE FROM session_model_costs WHERE session_id = ?1",
        params![session_id],
    )?;
    for model in &cost.models {
        tx.execute(
            "INSERT INTO session_model_costs (
                session_id, model, cost_usd, input_tokens, output_tokens, thinking_tokens,
                cache_read_tokens, cache_creation_tokens, cache_creation_5m_tokens,
                cache_creation_1h_tokens, web_search_requests
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                session_id,
                model.model,
                model.cost_usd,
                model.input_tokens,
                model.output_tokens,
                model.thinking_tokens,
                model.cache_read_tokens,
                model.cache_creation_tokens,
                model.cache_creation_5m_tokens,
                model.cache_creation_1h_tokens,
                model.web_search_requests
            ],
        )?;
    }
    Ok(())
}

fn merge_detail_json(existing: &str, incoming: &str) -> String {
    let mut base = serde_json::from_str::<Value>(existing).unwrap_or(Value::Object(Default::default()));
    let patch = serde_json::from_str::<Value>(incoming).unwrap_or(Value::Object(Default::default()));
    if let (Value::Object(ref mut base_map), Value::Object(patch_map)) = (&mut base, patch) {
        for (k, v) in patch_map {
            base_map.insert(k, v);
        }
    }
    base.to_string()
}

fn refresh_aggregates(tx: &rusqlite::Transaction<'_>, session_id: &str) -> Result<(), StoreError> {
    tx.execute(
        "UPDATE sessions SET
            user_prompt_count = (SELECT COUNT(*) FROM events WHERE session_id = ?1 AND event_type = 'user_prompt'),
            skill_count = (SELECT COUNT(*) FROM events WHERE session_id = ?1 AND event_type = 'skill'),
            subagent_count = (SELECT COUNT(*) FROM events WHERE session_id = ?1 AND event_type = 'subagent'),
            compaction_count = (SELECT COUNT(*) FROM events WHERE session_id = ?1 AND event_type = 'compaction'),
            total_input_tokens = (SELECT COALESCE(SUM(input_tokens),0) FROM token_samples WHERE session_id = ?1),
            total_output_tokens = (SELECT COALESCE(SUM(output_tokens),0) FROM token_samples WHERE session_id = ?1),
            total_cache_read_tokens = (SELECT COALESCE(SUM(cache_read_tokens),0) FROM token_samples WHERE session_id = ?1),
            total_cache_creation_tokens = (SELECT COALESCE(SUM(cache_creation_tokens),0) FROM token_samples WHERE session_id = ?1)
         WHERE id = ?1",
        params![session_id],
    )?;
    Ok(())
}

fn short_id(id: &str) -> String {
    id.chars().take(8).collect::<String>() + "…"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ingest::SessionDelta;
    use tempfile::tempdir;

    fn delta(id: &str, started_at: &str, ended_at: &str, title: &str) -> SessionDelta {
        SessionDelta {
            session_id: id.to_string(),
            project_slug: "-test".into(),
            source_path: format!("/tmp/{id}.jsonl"),
            custom_title: Some(title.into()),
            started_at: Some(started_at.into()),
            ended_at: Some(ended_at.into()),
            ..Default::default()
        }
    }

    #[test]
    fn list_sessions_newest_first_by_date() {
        let dir = tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).unwrap();

        store
            .apply_delta(
                &delta(
                    "old",
                    "2026-01-01T00:00:00.000Z",
                    "2026-01-01T01:00:00.000Z",
                    "old",
                ),
                1,
            )
            .unwrap();
        store
            .apply_delta(
                &delta(
                    "mid",
                    "2026-02-01T00:00:00.000Z",
                    "2026-02-01T01:00:00.000Z",
                    "mid",
                ),
                1,
            )
            .unwrap();
        store
            .apply_delta(
                &delta(
                    "new",
                    "2026-03-01T00:00:00.000Z",
                    "2026-03-01T01:00:00.000Z",
                    "new",
                ),
                1,
            )
            .unwrap();

        // Same last_ingested_at second: secondary key must order by ended/started DESC.
        {
            let conn = store.conn.lock();
            conn.execute(
                "UPDATE sessions SET last_ingested_at = '2026-03-15 12:00:00'",
                [],
            )
            .unwrap();
        }

        let ids: Vec<_> = store
            .list_sessions()
            .unwrap()
            .into_iter()
            .map(|s| s.id)
            .collect();
        assert_eq!(ids, vec!["new", "mid", "old"]);
    }

    #[test]
    fn list_sessions_prefers_last_ingested_activity() {
        let dir = tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).unwrap();

        store
            .apply_delta(
                &delta(
                    "older-session",
                    "2026-01-01T00:00:00.000Z",
                    "2026-01-01T01:00:00.000Z",
                    "older",
                ),
                1,
            )
            .unwrap();
        store
            .apply_delta(
                &delta(
                    "newer-session",
                    "2026-06-01T00:00:00.000Z",
                    "2026-06-01T01:00:00.000Z",
                    "newer",
                ),
                1,
            )
            .unwrap();

        {
            let conn = store.conn.lock();
            conn.execute(
                "UPDATE sessions SET last_ingested_at = '2026-01-10 00:00:00' WHERE id = 'newer-session'",
                [],
            )
            .unwrap();
            conn.execute(
                "UPDATE sessions SET last_ingested_at = '2026-06-10 00:00:00' WHERE id = 'older-session'",
                [],
            )
            .unwrap();
        }

        let ids: Vec<_> = store
            .list_sessions()
            .unwrap()
            .into_iter()
            .map(|s| s.id)
            .collect();
        // Recent Heimdall activity wins over older session calendar dates.
        assert_eq!(ids, vec!["older-session", "newer-session"]);
    }

    #[test]
    fn touch_session_path_does_not_revive_stale() {
        let dir = tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).unwrap();
        let path = dir.path().join("sess.jsonl");
        std::fs::write(&path, "").unwrap();

        store
            .apply_delta(
                &delta(
                    "stale",
                    "2026-01-01T00:00:00.000Z",
                    "2026-01-01T01:00:00.000Z",
                    "stale",
                ),
                10,
            )
            .unwrap();

        {
            let conn = store.conn.lock();
            conn.execute(
                "UPDATE sessions SET is_live = 0, last_ingested_at = '2020-01-01 00:00:00' WHERE id = 'stale'",
                [],
            )
            .unwrap();
        }

        let before = store.get_session("stale").unwrap().unwrap();
        assert!(!before.is_live);

        store
            .touch_session_path("stale", &path, "-test", 10)
            .unwrap();

        let after = store.get_session("stale").unwrap().unwrap();
        assert!(!after.is_live);
        {
            let conn = store.conn.lock();
            let last: String = conn
                .query_row(
                    "SELECT last_ingested_at FROM sessions WHERE id = 'stale'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(last, "2020-01-01 00:00:00");
        }
        // Path may refresh without flipping liveness.
        assert_eq!(after.source_path, path.display().to_string());
    }
}
