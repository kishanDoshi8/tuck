// PreToolUse hook: ask the user before Claude adds a dependency.
//
// When it runs: before Claude's Bash/PowerShell tool runs a command, and
// before its Edit/Write/MultiEdit tools change a file (see the "matcher" in
// .claude/settings.json).
// Why: CLAUDE.md says "Ask before adding any dependency, Rust or npm". This
// hook turns that rule into a permission prompt, so it holds even when Claude
// forgets it, and in permission modes that would otherwise run the call
// without asking.
// What counts as adding a dependency:
//   - shell: `cargo add`, and `npm install/i/add <package>` (or the yarn,
//     pnpm and bun equivalents). A plain `npm install` or `npm ci`, which only
//     installs what package-lock.json already lists, is not.
//   - files: an edit that adds a name to a dependency table of a Cargo.toml
//     or to the dependency lists of a package.json. Version or feature
//     changes to an existing dependency are not, and neither is opting a
//     crate into one already in [workspace.dependencies] (`foo.workspace =
//     true`), since those were approved when they were added there.
// Output: for a match, JSON asking for the user's permission
// ("permissionDecision": "ask") with the reason; otherwise nothing, and the
// normal permission rules apply.
//
// This is a guard against mistakes, not a sandbox: a dependency added some
// other way (a script that writes the manifest, say) is not caught.

import { existsSync, readFileSync } from "node:fs";
import { dirname, isAbsolute, join, resolve } from "node:path";

const input = JSON.parse(readFileSync(0, "utf8") || "{}");
const tool = input.tool_name ?? "";
const toolInput = input.tool_input ?? {};
const projectDir = process.env.CLAUDE_PROJECT_DIR || input.cwd || process.cwd();

function ask(reason) {
  process.stdout.write(
    JSON.stringify({
      hookSpecificOutput: {
        hookEventName: "PreToolUse",
        permissionDecision: "ask",
        permissionDecisionReason:
          `${reason}. Project rule (CLAUDE.md): ask before adding any dependency; ` +
          "Claude should say what it is for and what the alternative without it is.",
      },
    }),
  );
  process.exit(0);
}

// ---- Shell commands ------------------------------------------------------

// npm subcommands (with npm's own aliases and typo fixes) that add packages
// when given a name.
const NPM_INSTALL = new Set([
  "install", "i", "in", "ins", "inst", "insta", "instal", "isnt", "isnta", "isntal", "isntall", "add",
]);
// Flags whose value is a separate word, so that word is not a package name.
const FLAGS_WITH_VALUE = new Set(["--prefix", "-C", "--workspace", "-w", "--registry", "--cwd", "--dir"]);

function shellAddsDependency(command) {
  // One segment per simple command; quotes are dropped since we only look at
  // words, not at what the shell would do with them.
  const segments = command.split(/&&|\|\||[;|\n]/);
  for (const segment of segments) {
    const words = segment.replace(/["'`]/g, " ").trim().split(/\s+/).filter(Boolean);
    for (let i = 0; i < words.length; i++) {
      const word = words[i].toLowerCase();
      const next = (words[i + 1] ?? "").toLowerCase();
      if (word === "cargo" && next === "add") {
        return "`cargo add` adds a Rust dependency";
      }
      if (["yarn", "pnpm", "bun"].includes(word) && next === "add") {
        return `\`${word} add\` adds an npm dependency`;
      }
      if (word === "npm" || word === "npm.cmd") {
        const packages = npmInstallPackages(words.slice(i + 1));
        if (packages.length > 0) {
          return `\`npm install ${packages.join(" ")}\` adds npm packages`;
        }
      }
    }
  }
  return null;
}

// Returns the package names an npm command line installs (empty if none).
function npmInstallPackages(args) {
  let i = 0;
  // Global flags before the subcommand, e.g. `npm --prefix app install x`.
  while (i < args.length && args[i].startsWith("-")) {
    i += FLAGS_WITH_VALUE.has(args[i]) ? 2 : 1;
  }
  if (!NPM_INSTALL.has((args[i] ?? "").toLowerCase())) {
    return [];
  }
  const packages = [];
  for (i += 1; i < args.length; i++) {
    const arg = args[i];
    if (FLAGS_WITH_VALUE.has(arg)) {
      i += 1;
    } else if (/^[0-9]*[<>]/.test(arg)) {
      break; // redirection: the rest is not npm's
    } else if (!arg.startsWith("-")) {
      packages.push(arg);
    }
  }
  return packages;
}

// ---- File edits ----------------------------------------------------------

// The file content an Edit/Write/MultiEdit would produce, or null if the
// edit would not apply (the tool itself then fails, so nothing to guard).
function contentAfter(before) {
  if (tool === "Write") {
    return toolInput.content ?? "";
  }
  const edits = tool === "MultiEdit" ? (toolInput.edits ?? []) : [toolInput];
  let text = before;
  for (const edit of edits) {
    const oldText = edit.old_string ?? "";
    if (!text.includes(oldText)) {
      return null;
    }
    text = edit.replace_all ? text.split(oldText).join(edit.new_string ?? "") : text.replace(oldText, () => edit.new_string ?? "");
  }
  return text;
}

// Dependency names in a Cargo.toml, from every dependency table:
// [dependencies], [dev-dependencies], [build-dependencies],
// [workspace.dependencies], [target.'cfg(..)'.dependencies], and the
// one-table-per-crate form [dependencies.foo]. A line-based reader is enough
// for manifests written by hand, and saves a TOML dependency.
function cargoDependencies(text) {
  const names = new Set();
  let inTable = false;
  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim();
    const header = line.match(/^\[([^\]]+)\]/);
    if (header) {
      const parts = header[1].split(".").map((p) => p.trim().replace(/^["']|["']$/g, ""));
      const index = parts.findIndex((p) => /^(dev-|build-)?dependencies$/.test(p));
      inTable = index !== -1 && index === parts.length - 1;
      if (index !== -1 && index === parts.length - 2) {
        names.add(parts[index + 1].toLowerCase()); // [dependencies.foo]
      }
      continue;
    }
    if (!inTable) {
      continue;
    }
    // `foo = "1"`, `foo = { .. }`, `foo.workspace = true`, `"foo" = ..`.
    const key = line.match(/^["']?([A-Za-z0-9_-]+)["']?\s*(\.|=)/);
    if (key) {
      names.add(key[1].toLowerCase());
    }
  }
  return names;
}

function npmDependencies(text) {
  let json;
  try {
    json = JSON.parse(text);
  } catch {
    return null;
  }
  const names = new Set();
  for (const field of ["dependencies", "devDependencies", "optionalDependencies", "peerDependencies"]) {
    for (const name of Object.keys(json?.[field] ?? {})) {
      names.add(name);
    }
  }
  return names;
}

// Crates already approved in the workspace root, which any member crate may
// opt into without asking again.
function workspaceDependencies() {
  const root = join(projectDir, "Cargo.toml");
  if (!existsSync(root)) {
    return new Set();
  }
  const text = readFileSync(root, "utf8");
  const names = new Set();
  let inTable = false;
  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (line.startsWith("[")) {
      inTable = line === "[workspace.dependencies]";
      continue;
    }
    const key = inTable && line.match(/^["']?([A-Za-z0-9_-]+)["']?\s*(\.|=)/);
    if (key) {
      names.add(key[1].toLowerCase());
    }
  }
  return names;
}

function editAddsDependency() {
  const filePath = toolInput.file_path ?? "";
  const name = filePath.split(/[\\/]/).pop();
  if (name !== "Cargo.toml" && name !== "package.json") {
    return null;
  }
  const absolute = isAbsolute(filePath) ? filePath : resolve(input.cwd ?? projectDir, filePath);
  // node_modules has many package.json files that are not ours.
  if (absolute.split(/[\\/]/).includes("node_modules")) {
    return null;
  }
  const before = existsSync(absolute) ? readFileSync(absolute, "utf8") : "";
  const after = contentAfter(before);
  if (after === null) {
    return null;
  }

  let added;
  if (name === "Cargo.toml") {
    const known = cargoDependencies(before);
    // The root manifest is where new crates get approved, so its own
    // workspace table does not count as already known when editing it.
    const isRoot = resolve(dirname(absolute)) === resolve(projectDir);
    if (!isRoot) {
      for (const dep of workspaceDependencies()) {
        known.add(dep);
      }
    }
    added = [...cargoDependencies(after)].filter((dep) => !known.has(dep));
  } else {
    const known = npmDependencies(before) ?? new Set();
    const now = npmDependencies(after);
    added = now === null ? [] : [...now].filter((dep) => !known.has(dep));
  }
  return added.length > 0 ? `This edit adds ${added.join(", ")} to ${name}` : null;
}

// ---- Dispatch ------------------------------------------------------------

let reason = null;
if (tool === "Bash" || tool === "PowerShell") {
  reason = shellAddsDependency(toolInput.command ?? "");
} else if (tool === "Edit" || tool === "Write" || tool === "MultiEdit") {
  reason = editAddsDependency();
}
if (reason !== null) {
  ask(reason);
}
process.exit(0);
