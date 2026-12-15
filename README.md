# Heimdall

Desktop app (Tauri) that monitors **Claude Code** JSONL transcripts into a durable local SQLite store and shows session timeline, usage, and cost.

![Heimdall session cost view](docs/images/heimdall-session.png)

**Stack:** Tauri 2 + React / TypeScript + SQLite (rusqlite).

## Features

- Watches `~/.claude/projects` for top-level session `*.jsonl` files and ingests them into an app-owned database
- Live and History session lists (newest-first), with directory filtering
- Session detail: prompts, skills, subagents, tools, token/context charts, compaction
- Session cost from Claude cost-state (totals and per-model breakdown)
- Timeline replay: play / scrub / speed through events (visualization only)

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

## Environment

| Variable | Purpose |
| --- | --- |
| `CLAUDE_CONFIG_DIR` | Claude Code config root (default `~/.claude`) |
| `HEIMDALL_DATA_DIR` | Heimdall data directory (contains `heimdall.db`) |
