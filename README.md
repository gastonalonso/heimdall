# Heimdall

Desktop app that watches **Claude Code** session JSONL transcripts on your machine, imports them into an app-owned SQLite store, and shows live + historical session telemetry (prompts, skills, subagents, token/context charts, compaction).

Stack: **Tauri 2 + React + TypeScript + SQLite (rusqlite)**.

## Requirements

Install these **before** `npm run tauri dev` (Tauri shells out to `cargo metadata`; a missing `cargo` fails immediately with `os error 2`).

- Node.js 20+ and npm
- **Rust stable + Cargo** on `PATH` (edition 2021)
  - Install: `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y`
  - Then load Cargo for this shell: `source "$HOME/.cargo/env"` (or open a new terminal)
  - Check: `cargo --version` and `rustc --version`
- **macOS:** Xcode Command Line Tools (`xcode-select --install` if `xcode-select -p` fails)
- **Linux:** WebKitGTK 4.1 + GTK 3 (see [Tauri prerequisites](https://tauri.app/start/prerequisites/))

## Quick start

```bash
# macOS/Linux: ensure cargo is available in this shell
source "$HOME/.cargo/env"   # after rustup install, if needed

npm install
npm run tauri dev
```

Production build:

```bash
npm run tauri build
```

Tests:

```bash
npm run test:rust      # ingest + store (no GUI)
npm run test:unit      # directory filter + timeline helpers
npm run test:timeline  # timeline helpers only
```

## Where Claude Code JSONL lives

Default root (override with `CLAUDE_CONFIG_DIR`):

```text
~/.claude/projects/<mangled-cwd>/<session-uuid>.jsonl
```

- `<mangled-cwd>` is the absolute project path with `/` replaced by `-`
  (example: `/home/you/app` → `-home-you-app`).
- **Only top-level `*.jsonl` files are sessions.** Nested files under
  `<session-uuid>/subagents/` or `tool-results/` are overflow artifacts and are **not** ingested as sessions.
- Files are append-oriented; resumes may **replay** prior `uuid`s. Heimdall dedupes on `uuid` and counts token usage once per `message.id`.
- Partial trailing lines (live writes) are left for the next read pass.
- If a file shrinks (rewrite), Heimdall resets that session’s derived rows and re-reads from offset 0.

On first launch Heimdall recursively watches `~/.claude/projects` and scans existing top-level transcripts.

## Heimdall store location

Override with `HEIMDALL_DATA_DIR`.

| OS | Default |
| --- | --- |
| Linux | `~/.local/share/heimdall/heimdall.db` |
| macOS | `~/Library/Application Support/heimdall/heimdall.db` |

SQLite tables: `sessions`, `events`, `token_samples`, `ingested_uuids`. Events cover `user_prompt`, `system_prompt`, `skill`, `subagent`, `tool`, `compaction`, `tokens`, `title`.

## Fixture sample (no real Claude install)

```bash
mkdir -p ~/.claude/projects/-heimdall-fixtures
cp fixtures/sample-session.jsonl \
  ~/.claude/projects/-heimdall-fixtures/aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee.jsonl
npm run tauri dev
# then click Rescan if the watcher has not picked it up yet
```

## UI

- **Live / History** session list (live ≈ new bytes ingested within the last ~30 minutes). Rescan / no-new-bytes touches do not revive History sessions.
- Within each group, sessions are newest-first (`last_ingested_at`, then `ended_at` / `started_at`).
- Session detail: name, system prompts, user prompts, skills, subagents, token usage chart, context usage chart (with compaction counts).
- **Timeline replay**: play button on each session opens a separate view that animates prompts, skills, subagents, tokens, and context in timestamp order (variable speed + scrub). Visualization only — does not drive Claude or change live-session restore.

## Environment

| Variable | Purpose |
| --- | --- |
| `CLAUDE_CONFIG_DIR` | Claude Code config root (default `~/.claude`) |
| `HEIMDALL_DATA_DIR` | Heimdall data directory (contains `heimdall.db`) |
