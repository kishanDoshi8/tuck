// Turns the flat list of dotted keys into the tree the window shows:
// `stripe.test.secret_key` becomes stripe > test > secret_key. Pure
// functions, no React, so the shape is easy to reason about.
import type { TreeItem } from "../shared/api";

export interface TreeNode {
  /** The segment, spelled as in the first key that has it. */
  name: string;
  /** The dotted key up to and including this segment. */
  path: string;
  /** The item saved under exactly `path`, if any (a key can also be a branch). */
  item: TreeItem | null;
  children: TreeNode[];
  /** Items at or below this node. */
  count: number;
  /** Matched character positions in `name`, from the best-ranked item at or
   * below this node (items arrive best first, so the first one seen). */
  highlight: number[];
}

/** A node as a visible row, with its indentation level. */
export interface TreeRow {
  node: TreeNode;
  depth: number;
}

/** Paths compare ignoring case, like keys. */
export const pathId = (path: string) => path.toLowerCase();

/** `items` in rank order (best first). Siblings are sorted by name. */
export function buildTree(items: TreeItem[]): TreeNode[] {
  const roots: TreeNode[] = [];
  items.forEach((item) => {
    const segments = item.key.split(".");
    let level = roots;
    segments.forEach((segment, depth) => {
      let node = level.find((n) => pathId(n.name) === pathId(segment));
      if (!node) {
        node = {
          name: segment,
          path: segments.slice(0, depth + 1).join("."),
          item: null,
          children: [],
          count: 0,
          highlight: item.highlights[depth] ?? [],
        };
        level.push(node);
      }
      node.count += 1;
      if (depth === segments.length - 1) node.item = item;
      level = node.children;
    });
  });
  sortNodes(roots);
  return roots;
}

function sortNodes(nodes: TreeNode[]) {
  nodes.sort((a, b) => pathId(a.name).localeCompare(pathId(b.name)));
  for (const node of nodes) sortNodes(node.children);
}

/** The rows on screen: children of open nodes, or of all nodes when `openAll`. */
export function visibleRows(nodes: TreeNode[], open: Set<string>, openAll: boolean): TreeRow[] {
  const rows: TreeRow[] = [];
  const walk = (level: TreeNode[], depth: number) => {
    for (const node of level) {
      rows.push({ node, depth });
      if (node.children.length > 0 && (openAll || open.has(pathId(node.path)))) {
        walk(node.children, depth + 1);
      }
    }
  };
  walk(nodes, 0);
  return rows;
}

/** The node at `path`, if the tree has it. */
export function findNode(nodes: TreeNode[], path: string): TreeNode | null {
  let level = nodes;
  let found: TreeNode | null = null;
  for (const segment of path.split(".")) {
    found = level.find((n) => pathId(n.name) === pathId(segment)) ?? null;
    if (!found) return null;
    level = found.children;
  }
  return found;
}

/** `a.b.c` -> [`a`, `a.b`]: the branches to open so `path` is visible. */
export function ancestors(path: string): string[] {
  const segments = path.split(".");
  return segments.slice(0, -1).map((_, i) => segments.slice(0, i + 1).join("."));
}
