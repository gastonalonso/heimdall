import { invoke } from "@tauri-apps/api/core";
import type { PathsInfo, SessionDetail, SessionSummary } from "./types";

export const api = {
  getPaths: () => invoke<PathsInfo>("get_paths"),
  listSessions: () => invoke<SessionSummary[]>("list_sessions"),
  getSessionDetail: (id: string) =>
    invoke<SessionDetail | null>("get_session_detail", { id }),
  rescan: () => invoke<number>("rescan"),
  importFixture: (path: string) => invoke<string>("import_fixture", { path }),
};
