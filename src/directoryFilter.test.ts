/**
 * Run: node --experimental-strip-types --test src/directoryFilter.test.ts
 */
import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  ancestorPaths,
  buildDirectoryTree,
  collectDirectories,
  demangleProjectSlug,
  filterSessionsByDirectory,
  hasExcludedAncestor,
  isDirectoryExcluded,
  isPathUnderOrEqual,
  sessionDirectory,
  setDirectoryChecked,
} from "./directoryFilter.ts";
import type { SessionSummary } from "./types.ts";

function session(
  partial: Pick<SessionSummary, "id" | "projectSlug"> & Partial<SessionSummary>,
): SessionSummary {
  return {
    title: "",
    isLive: false,
    userPromptCount: 0,
    skillCount: 0,
    subagentCount: 0,
    compactionCount: 0,
    totalInputTokens: 0,
    totalOutputTokens: 0,
    totalCacheReadTokens: 0,
    totalCacheCreationTokens: 0,
    sourcePath: "",
    cwd: null,
    ...partial,
  };
}

describe("directoryFilter", () => {
  it("demangles Claude project slugs into readable paths", () => {
    assert.equal(demangleProjectSlug("-home-u-app"), "/home/u/app");
    assert.equal(demangleProjectSlug("-Users-me-Documents-Heimdall"), "/Users/me/Documents/Heimdall");
    assert.equal(demangleProjectSlug("unknown"), "unknown");
  });

  it("prefers cwd over projectSlug", () => {
    assert.equal(
      sessionDirectory({ cwd: "/tmp/demo", projectSlug: "-tmp-other" }),
      "/tmp/demo",
    );
    assert.equal(
      sessionDirectory({ cwd: null, projectSlug: "-Users-me-Heimdall" }),
      "/Users/me/Heimdall",
    );
  });

  it("collects unique sorted directories", () => {
    const sessions = [
      session({ id: "1", projectSlug: "-a-b", cwd: "/a/b" }),
      session({ id: "2", projectSlug: "-c-d", cwd: "/c/d" }),
      session({ id: "3", projectSlug: "-a-b", cwd: "/a/b" }),
    ];
    assert.deepEqual(collectDirectories(sessions), ["/a/b", "/c/d"]);
  });

  it("hides sessions in unchecked directories and keeps new dirs visible", () => {
    const sessions = [
      session({ id: "1", projectSlug: "-a-b", cwd: "/a/b" }),
      session({ id: "2", projectSlug: "-c-d", cwd: "/c/d" }),
    ];
    const unchecked = new Set(["/c/d"]);
    assert.deepEqual(
      filterSessionsByDirectory(sessions, unchecked).map((s) => s.id),
      ["1"],
    );

    const withNew = [...sessions, session({ id: "3", projectSlug: "-new", cwd: "/new" })];
    assert.ok(filterSessionsByDirectory(withNew, unchecked).some((s) => s.id === "3"));
  });

  it("matches path prefixes without false positives", () => {
    assert.equal(isPathUnderOrEqual("/a/b", "/a"), true);
    assert.equal(isPathUnderOrEqual("/a/b/c", "/a/b"), true);
    assert.equal(isPathUnderOrEqual("/a", "/a"), true);
    assert.equal(isPathUnderOrEqual("/ab", "/a"), false);
    assert.equal(isPathUnderOrEqual("/a", "/a/b"), false);
  });

  it("excludes a directory and all descendants via parent unchecked", () => {
    assert.equal(isDirectoryExcluded("/Users/me/app", new Set(["/Users/me"])), true);
    assert.equal(isDirectoryExcluded("/Users/me", new Set(["/Users/me"])), true);
    assert.equal(isDirectoryExcluded("/Users/other", new Set(["/Users/me"])), false);

    const sessions = [
      session({ id: "1", projectSlug: "x", cwd: "/Users/me/app" }),
      session({ id: "2", projectSlug: "x", cwd: "/Users/me/docs" }),
      session({ id: "3", projectSlug: "x", cwd: "/tmp/demo" }),
    ];
    assert.deepEqual(
      filterSessionsByDirectory(sessions, new Set(["/Users/me"])).map((s) => s.id),
      ["3"],
    );
  });

  it("builds a path tree from session directories", () => {
    const tree = buildDirectoryTree([
      "/Users/me/Documents/Heimdall",
      "/Users/me/Documents/Other",
      "/tmp/demo",
      "unknown",
    ]);
    assert.equal(tree.length, 3);
    const users = tree.find((n) => n.path === "/Users");
    assert.ok(users);
    assert.equal(users.children[0]?.path, "/Users/me");
    assert.equal(users.children[0]?.children[0]?.path, "/Users/me/Documents");
    assert.deepEqual(
      users.children[0]?.children[0]?.children.map((c) => c.path),
      ["/Users/me/Documents/Heimdall", "/Users/me/Documents/Other"],
    );
    assert.ok(tree.some((n) => n.path === "/tmp"));
    assert.ok(tree.some((n) => n.path === "unknown"));
  });

  it("toggle: restoring parent keeps explicit unchecked leaves", () => {
    let unchecked = new Set<string>();
    unchecked = setDirectoryChecked("/Users/me/docs", false, unchecked);
    unchecked = setDirectoryChecked("/Users/me", false, unchecked);
    assert.deepEqual([...unchecked].sort(), ["/Users/me", "/Users/me/docs"]);

    unchecked = setDirectoryChecked("/Users/me", true, unchecked);
    assert.deepEqual([...unchecked], ["/Users/me/docs"]);
    assert.equal(isDirectoryExcluded("/Users/me/docs", unchecked), true);
    assert.equal(isDirectoryExcluded("/Users/me/app", unchecked), false);

    unchecked = setDirectoryChecked("/Users/me/docs", true, unchecked);
    assert.deepEqual([...unchecked], []);
  });

  it("reports excluded ancestors for inherited checkbox state", () => {
    assert.deepEqual(ancestorPaths("/Users/me/app"), ["/Users", "/Users/me"]);
    assert.equal(hasExcludedAncestor("/Users/me/app", new Set(["/Users"])), true);
    assert.equal(hasExcludedAncestor("/Users/me/app", new Set(["/Users/me/app"])), false);
  });
});
