import type { SessionSummary } from "./types";

const STORAGE_KEY = "heimdall.directoryFilter.unchecked";

export type DirectoryTreeNode = {
  /** Full path for this node (e.g. `/Users/me`). */
  path: string;
  /** Last path segment for display (e.g. `me`). */
  label: string;
  children: DirectoryTreeNode[];
};

/** Claude Code mangles absolute paths by replacing `/` with `-`. */
export function demangleProjectSlug(slug: string): string {
  if (!slug || slug === "unknown") return slug;
  if (slug.startsWith("-")) {
    return `/${slug.slice(1).split("-").join("/")}`;
  }
  return slug.split("-").join("/");
}

/** Clearest user-facing directory key for a session. */
export function sessionDirectory(session: Pick<SessionSummary, "cwd" | "projectSlug">): string {
  const cwd = session.cwd?.trim();
  if (cwd) return cwd;
  return demangleProjectSlug(session.projectSlug);
}

export function collectDirectories(sessions: SessionSummary[]): string[] {
  const dirs = new Set<string>();
  for (const session of sessions) {
    dirs.add(sessionDirectory(session));
  }
  return [...dirs].sort((a, b) => a.localeCompare(b));
}

/**
 * True when `path` equals `ancestor`, or is nested under it
 * (`/a/b` is under `/a`; `/ab` is not).
 */
export function isPathUnderOrEqual(path: string, ancestor: string): boolean {
  if (path === ancestor) return true;
  if (ancestor === "/") return path.startsWith("/");
  const boundary = ancestor.endsWith("/") ? ancestor : `${ancestor}/`;
  return path.startsWith(boundary);
}

/** Session / node is hidden when it or any ancestor path is in the unchecked set. */
export function isDirectoryExcluded(directory: string, unchecked: Set<string>): boolean {
  for (const excluded of unchecked) {
    if (isPathUnderOrEqual(directory, excluded)) return true;
  }
  return false;
}

/** Strict ancestors only (excludes `path` itself), root-first. */
export function ancestorPaths(path: string): string[] {
  const { absolute, segments } = splitPathSegments(path);
  const out: string[] = [];
  for (let i = 0; i < segments.length - 1; i++) {
    out.push(joinSegments(absolute, segments, i));
  }
  return out;
}

export function hasExcludedAncestor(path: string, unchecked: Set<string>): boolean {
  return ancestorPaths(path).some((ancestor) => unchecked.has(ancestor));
}

/**
 * Checkbox model (documented for Settings):
 * - Persist an explicit unchecked set in localStorage (same key as before).
 * - Unchecking a node excludes that path and every descendant (prefix match).
 * - Checking a node removes only that path; descendant paths that remain in the
 *   set stay excluded ("keep explicit unchecked leaves").
 * - While an ancestor is unchecked, child checkboxes are inherited-off / disabled.
 */
export function setDirectoryChecked(
  path: string,
  checked: boolean,
  unchecked: Set<string>,
): Set<string> {
  const next = new Set(unchecked);
  if (checked) next.delete(path);
  else next.add(path);
  return next;
}

type MutableNode = {
  path: string;
  label: string;
  children: Map<string, MutableNode>;
};

function splitPathSegments(dir: string): { absolute: boolean; segments: string[] } {
  if (dir === "/") return { absolute: true, segments: ["/"] };
  if (dir.startsWith("/")) {
    return { absolute: true, segments: dir.slice(1).split("/").filter(Boolean) };
  }
  return { absolute: false, segments: dir.split("/").filter(Boolean) };
}

function joinSegments(absolute: boolean, segments: string[], endIndex: number): string {
  if (segments.length === 1 && segments[0] === "/") return "/";
  const body = segments.slice(0, endIndex + 1).join("/");
  return absolute ? `/${body}` : body;
}

/** Build a collapsible path tree from session directory keys. */
export function buildDirectoryTree(directories: string[]): DirectoryTreeNode[] {
  const roots = new Map<string, MutableNode>();

  for (const dir of directories) {
    const { absolute, segments } = splitPathSegments(dir);
    if (segments.length === 0) continue;

    let map = roots;
    for (let i = 0; i < segments.length; i++) {
      const segment = segments[i];
      const key = absolute && i === 0 ? `/${segment}` : segment;
      let node = map.get(key);
      if (!node) {
        const path = joinSegments(absolute, segments, i);
        const label = segment === "/" ? "/" : segment;
        node = { path, label, children: new Map() };
        map.set(key, node);
      }
      map = node.children;
    }
  }

  function toList(map: Map<string, MutableNode>): DirectoryTreeNode[] {
    return [...map.values()]
      .sort((a, b) => a.label.localeCompare(b.label))
      .map((node) => ({
        path: node.path,
        label: node.label,
        children: toList(node.children),
      }));
  }

  return toList(roots);
}

export function loadUncheckedDirectories(): Set<string> {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return new Set();
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return new Set();
    return new Set(parsed.filter((value): value is string => typeof value === "string"));
  } catch {
    return new Set();
  }
}

export function saveUncheckedDirectories(unchecked: Set<string>): void {
  localStorage.setItem(STORAGE_KEY, JSON.stringify([...unchecked].sort()));
}

export function filterSessionsByDirectory(
  sessions: SessionSummary[],
  unchecked: Set<string>,
): SessionSummary[] {
  if (unchecked.size === 0) return sessions;
  return sessions.filter((session) => !isDirectoryExcluded(sessionDirectory(session), unchecked));
}
