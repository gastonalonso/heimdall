import { useState } from "react";
import {
  buildDirectoryTree,
  collectDirectories,
  hasExcludedAncestor,
  isDirectoryExcluded,
  type DirectoryTreeNode,
} from "../directoryFilter";
import type { SessionSummary } from "../types";

export function DirectoryFilter({
  sessions,
  unchecked,
  onToggle,
}: {
  sessions: SessionSummary[];
  unchecked: Set<string>;
  onToggle: (directory: string, checked: boolean) => void;
}) {
  const directories = collectDirectories(sessions);
  const tree = buildDirectoryTree(directories);
  /** Paths the user has expanded; nodes start collapsed. */
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set());

  if (directories.length === 0) {
    return (
      <p className="directory-filter-empty">
        No directories yet — sessions will appear here after ingest.
      </p>
    );
  }

  function toggleExpanded(path: string) {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  }

  return (
    <ul className="directory-filter-tree" aria-label="Filter by directory">
      {tree.map((node) => (
        <TreeNode
          key={node.path}
          node={node}
          depth={0}
          unchecked={unchecked}
          expanded={expanded}
          onToggleExpanded={toggleExpanded}
          onToggle={onToggle}
        />
      ))}
    </ul>
  );
}

function TreeNode({
  node,
  depth,
  unchecked,
  expanded,
  onToggleExpanded,
  onToggle,
}: {
  node: DirectoryTreeNode;
  depth: number;
  unchecked: Set<string>;
  expanded: Set<string>;
  onToggleExpanded: (path: string) => void;
  onToggle: (directory: string, checked: boolean) => void;
}) {
  const hasChildren = node.children.length > 0;
  const isExpanded = expanded.has(node.path);
  const inheritedOff = hasExcludedAncestor(node.path, unchecked);
  const checked = !isDirectoryExcluded(node.path, unchecked);
  const id = `dir-filter-${encodeURIComponent(node.path)}`;

  return (
    <li className="directory-filter-node">
      <div
        className={`directory-filter-row${inheritedOff ? " inherited" : ""}`}
        style={{ paddingLeft: `${0.7 + depth * 0.85}rem` }}
      >
        {hasChildren ? (
          <button
            type="button"
            className="directory-filter-twist"
            aria-expanded={isExpanded}
            aria-label={isExpanded ? `Collapse ${node.label}` : `Expand ${node.label}`}
            onClick={() => onToggleExpanded(node.path)}
          >
            <span aria-hidden>{isExpanded ? "▾" : "▸"}</span>
          </button>
        ) : (
          <span className="directory-filter-twist spacer" aria-hidden />
        )}
        <label className="directory-filter-label" htmlFor={id} title={node.path}>
          <input
            id={id}
            type="checkbox"
            checked={checked}
            disabled={inheritedOff}
            onChange={(e) => onToggle(node.path, e.target.checked)}
          />
          <span>{node.label}</span>
        </label>
      </div>
      {hasChildren && isExpanded && (
        <ul className="directory-filter-children">
          {node.children.map((child) => (
            <TreeNode
              key={child.path}
              node={child}
              depth={depth + 1}
              unchecked={unchecked}
              expanded={expanded}
              onToggleExpanded={onToggleExpanded}
              onToggle={onToggle}
            />
          ))}
        </ul>
      )}
    </li>
  );
}
