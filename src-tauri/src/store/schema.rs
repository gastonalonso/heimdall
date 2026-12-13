use rusqlite::Connection;

pub fn migrate(conn: &Connection) -> Result<(), rusqlite::Error> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS sessions (
            id TEXT PRIMARY KEY,
            project_slug TEXT NOT NULL,
            cwd TEXT,
            title TEXT NOT NULL DEFAULT '',
            custom_title TEXT,
            ai_title TEXT,
            source_path TEXT NOT NULL,
            started_at TEXT,
            ended_at TEXT,
            last_ingested_at TEXT,
            byte_offset INTEGER NOT NULL DEFAULT 0,
            is_live INTEGER NOT NULL DEFAULT 0,
            model TEXT,
            git_branch TEXT,
            total_input_tokens INTEGER NOT NULL DEFAULT 0,
            total_output_tokens INTEGER NOT NULL DEFAULT 0,
            total_cache_read_tokens INTEGER NOT NULL DEFAULT 0,
            total_cache_creation_tokens INTEGER NOT NULL DEFAULT 0,
            user_prompt_count INTEGER NOT NULL DEFAULT 0,
            skill_count INTEGER NOT NULL DEFAULT 0,
            subagent_count INTEGER NOT NULL DEFAULT 0,
            compaction_count INTEGER NOT NULL DEFAULT 0,
            extract_epoch INTEGER NOT NULL DEFAULT 0,
            total_cost_usd REAL,
            has_unknown_model_cost INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS events (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            session_id TEXT NOT NULL,
            uuid TEXT,
            event_type TEXT NOT NULL,
            timestamp TEXT,
            summary TEXT NOT NULL DEFAULT '',
            detail_json TEXT NOT NULL DEFAULT '{}',
            FOREIGN KEY(session_id) REFERENCES sessions(id) ON DELETE CASCADE
        );

        CREATE UNIQUE INDEX IF NOT EXISTS idx_events_dedup
            ON events(session_id, uuid, event_type)
            WHERE uuid IS NOT NULL;

        CREATE INDEX IF NOT EXISTS idx_events_session_type
            ON events(session_id, event_type);

        CREATE TABLE IF NOT EXISTS token_samples (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            session_id TEXT NOT NULL,
            message_id TEXT NOT NULL,
            timestamp TEXT,
            input_tokens INTEGER NOT NULL DEFAULT 0,
            output_tokens INTEGER NOT NULL DEFAULT 0,
            cache_read_tokens INTEGER NOT NULL DEFAULT 0,
            cache_creation_tokens INTEGER NOT NULL DEFAULT 0,
            context_tokens INTEGER NOT NULL DEFAULT 0,
            UNIQUE(session_id, message_id),
            FOREIGN KEY(session_id) REFERENCES sessions(id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS ingested_uuids (
            session_id TEXT NOT NULL,
            uuid TEXT NOT NULL,
            PRIMARY KEY(session_id, uuid),
            FOREIGN KEY(session_id) REFERENCES sessions(id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS session_model_costs (
            session_id TEXT NOT NULL,
            model TEXT NOT NULL,
            cost_usd REAL NOT NULL,
            input_tokens INTEGER NOT NULL DEFAULT 0,
            output_tokens INTEGER NOT NULL DEFAULT 0,
            thinking_tokens INTEGER NOT NULL DEFAULT 0,
            cache_read_tokens INTEGER NOT NULL DEFAULT 0,
            cache_creation_tokens INTEGER NOT NULL DEFAULT 0,
            cache_creation_5m_tokens INTEGER NOT NULL DEFAULT 0,
            cache_creation_1h_tokens INTEGER NOT NULL DEFAULT 0,
            web_search_requests INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY(session_id, model),
            FOREIGN KEY(session_id) REFERENCES sessions(id) ON DELETE CASCADE
        );
        "#,
    )?;
    // CREATE TABLE IF NOT EXISTS does not add columns to existing DBs that
    // predate `is_live` (or had it dropped). Backfill when missing.
    ensure_sessions_is_live_column(conn)?;
    ensure_sessions_extract_epoch_column(conn)?;
    ensure_sessions_total_cost_usd_column(conn)?;
    ensure_sessions_has_unknown_model_cost_column(conn)?;
    Ok(())
}

fn sessions_has_is_live(conn: &Connection) -> Result<bool, rusqlite::Error> {
    let mut stmt =
        conn.prepare("SELECT 1 FROM pragma_table_info('sessions') WHERE name = 'is_live'")?;
    stmt.exists([])
}

fn ensure_sessions_is_live_column(conn: &Connection) -> Result<(), rusqlite::Error> {
    if !sessions_has_is_live(conn)? {
        conn.execute(
            "ALTER TABLE sessions ADD COLUMN is_live INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    Ok(())
}

fn sessions_has_column(conn: &Connection, name: &str) -> Result<bool, rusqlite::Error> {
    let mut stmt = conn.prepare("SELECT 1 FROM pragma_table_info('sessions') WHERE name = ?1")?;
    stmt.exists(rusqlite::params![name])
}

fn ensure_sessions_extract_epoch_column(conn: &Connection) -> Result<(), rusqlite::Error> {
    if !sessions_has_column(conn, "extract_epoch")? {
        conn.execute(
            "ALTER TABLE sessions ADD COLUMN extract_epoch INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    Ok(())
}

fn ensure_sessions_total_cost_usd_column(conn: &Connection) -> Result<(), rusqlite::Error> {
    if !sessions_has_column(conn, "total_cost_usd")? {
        conn.execute("ALTER TABLE sessions ADD COLUMN total_cost_usd REAL", [])?;
    }
    Ok(())
}

fn ensure_sessions_has_unknown_model_cost_column(conn: &Connection) -> Result<(), rusqlite::Error> {
    if !sessions_has_column(conn, "has_unknown_model_cost")? {
        conn.execute(
            "ALTER TABLE sessions ADD COLUMN has_unknown_model_cost INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    #[test]
    fn migrate_adds_is_live_when_sessions_table_lacks_it() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE sessions (
                id TEXT PRIMARY KEY,
                project_slug TEXT NOT NULL,
                cwd TEXT,
                title TEXT NOT NULL DEFAULT '',
                custom_title TEXT,
                ai_title TEXT,
                source_path TEXT NOT NULL,
                started_at TEXT,
                ended_at TEXT,
                last_ingested_at TEXT,
                byte_offset INTEGER NOT NULL DEFAULT 0,
                model TEXT,
                git_branch TEXT,
                total_input_tokens INTEGER NOT NULL DEFAULT 0,
                total_output_tokens INTEGER NOT NULL DEFAULT 0,
                total_cache_read_tokens INTEGER NOT NULL DEFAULT 0,
                total_cache_creation_tokens INTEGER NOT NULL DEFAULT 0,
                user_prompt_count INTEGER NOT NULL DEFAULT 0,
                skill_count INTEGER NOT NULL DEFAULT 0,
                subagent_count INTEGER NOT NULL DEFAULT 0,
                compaction_count INTEGER NOT NULL DEFAULT 0
            );
            INSERT INTO sessions (id, project_slug, source_path)
            VALUES ('s1', '-test', '/tmp/s1.jsonl');
            "#,
        )
        .unwrap();

        assert!(!sessions_has_is_live(&conn).unwrap());

        migrate(&conn).unwrap();

        assert!(sessions_has_is_live(&conn).unwrap());
        let is_live: i64 = conn
            .query_row(
                "SELECT is_live FROM sessions WHERE id = 's1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(is_live, 0);

        // Idempotent on a second migrate.
        migrate(&conn).unwrap();
        assert!(sessions_has_is_live(&conn).unwrap());
        assert!(sessions_has_column(&conn, "extract_epoch").unwrap());
        assert!(sessions_has_column(&conn, "total_cost_usd").unwrap());
        assert!(sessions_has_column(&conn, "has_unknown_model_cost").unwrap());
    }
}
