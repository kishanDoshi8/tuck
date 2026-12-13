// Stop hook: lint, test and typecheck what changed when Claude finishes a task.
//
// When it runs: each time Claude is about to end its turn.
// Input: JSON on stdin, including "stop_hook_active" (true if Claude is
// already continuing because this hook blocked it once).
// Exit codes:
//   0 = all good, Claude may stop
//   2 = Claude may NOT stop yet; stderr is fed back to Claude, which must
//       report the failures to you (and fix them if they are in scope)
//
// Which checks run depends on the files changed: uncommitted files plus
// commits not yet on the upstream branch (or on origin/main when the branch
// has no upstream). Rust changes run clippy and cargo test; frontend changes
// run the TypeScript typecheck. A docs-only change runs nothing. If git cannot
// tell what changed, every check runs.
//
// Loop guard: if stop_hook_active is true we already blocked once this
// turn, so we report again but let Claude stop instead of looping forever.

import { spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";

const MAX_LINES = 80; // keep feedback short; the end of the output has the summary

const input = JSON.parse(readFileSync(0, "utf8") || "{}");
const projectDir = process.env.CLAUDE_PROJECT_DIR || input.cwd || process.cwd();

function git(args) {
  const result = spawnSync("git", args, { cwd: projectDir, encoding: "utf8" });
  return result.status === 0 ? result.stdout : null;
}

// Returns the changed paths (relative to the repo root, forward slashes), or
// null if git could not answer.
function changedFiles() {
  // -z: NUL-separated, so paths with spaces or non-ASCII names come through
  // unquoted. A rename entry is followed by its old path, which we keep too.
  const status = git(["status", "--porcelain=v1", "-z", "-uall"]);
  if (status === null) {
    return null;
  }
  const files = new Set();
  const parts = status.split("\0").filter(Boolean);
  for (let i = 0; i < parts.length; i++) {
    const code = parts[i].slice(0, 2);
    files.add(parts[i].slice(3));
    if (code.includes("R") || code.includes("C")) {
      files.add(parts[++i]);
    }
  }

  // Commits made during the task are checked too, so committing before
  // stopping does not skip the checks.
  const base =
    git(["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"])?.trim() ||
    (git(["rev-parse", "--verify", "--quiet", "origin/main"]) !== null ? "origin/main" : null);
  if (base === null) {
    return null;
  }
  const committed = git(["diff", "--name-only", "-z", `${base}...HEAD`]);
  if (committed === null) {
    return null;
  }
  for (const file of committed.split("\0").filter(Boolean)) {
    files.add(file);
  }
  return [...files];
}

// Anything that changes what cargo builds: Rust sources, manifests, toolchain
// and lint config, and the Tauri crate's folder (tauri.conf.json and the
// capabilities are read at build time).
function isRustInput(file) {
  const name = file.split("/").pop();
  return (
    file.endsWith(".rs") ||
    ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "clippy.toml", "rustfmt.toml"].includes(name) ||
    file.startsWith("app/src-tauri/")
  );
}

// Anything tsc reads (see "include" in app/tsconfig.json) or that changes the
// installed type packages.
function isFrontendInput(file) {
  return (
    file.startsWith("app/src/") ||
    ["app/vite.config.ts", "app/tsconfig.json", "app/package.json", "app/package-lock.json"].includes(file)
  );
}

const changed = changedFiles();
const runRust = changed === null || changed.some(isRustInput);
const runFrontend = changed === null || changed.some(isFrontendInput);

const failures = [];

function run(label, command, args, cwd) {
  const result = spawnSync(command, args, { cwd, encoding: "utf8" });
  if (result.error) {
    failures.push(`${label}: could not run ${command}: ${result.error.message}`);
    return;
  }
  if (result.status !== 0) {
    const lines = `${result.stdout}\n${result.stderr}`.trim().split(/\r?\n/);
    failures.push(`--- ${label} failed ---\n${lines.slice(-MAX_LINES).join("\n")}`);
  }
}

if (runRust) {
  run("cargo clippy", "cargo", ["clippy", "--workspace", "--all-targets", "--quiet", "--", "-D", "warnings"], projectDir);
  run("cargo test", "cargo", ["test", "--workspace", "--quiet"], projectDir);
}

if (runFrontend) {
  // Same check as `npm run typecheck`, but calls tsc through node directly:
  // spawning `npm` needs a shell on Windows (npm.cmd), and this does not.
  const appDir = join(projectDir, "app");
  const tsc = join(appDir, "node_modules", "typescript", "bin", "tsc");
  if (existsSync(tsc)) {
    run("typecheck (app)", process.execPath, [tsc, "--noEmit", "-p", "."], appDir);
  } else {
    failures.push(
      "typecheck (app): TypeScript is not installed. Run `npm ci` in app/ " +
        "(it installs only what package-lock.json lists), then check again.",
    );
  }
}

if (failures.length === 0) {
  process.exit(0);
}

const report =
  "Workspace checks failed. Tell the user which checks failed and why " +
  "(fix them only if they are part of the current task):\n\n" +
  failures.join("\n\n") +
  "\n";

process.stderr.write(report);
process.exit(input.stop_hook_active ? 0 : 2);
