// PostToolUse hook: format Rust code after Claude edits a .rs file.
//
// When it runs: right after Claude's Edit/Write tool succeeds (see the
// "matcher" in .claude/settings.json).
// Input: JSON on stdin, e.g. { "tool_name": "Edit", "tool_input": { "file_path": "..." }, ... }
// Exit codes:
//   0 = fine, nothing shown to Claude
//   2 = stderr is shown to Claude as feedback (the edit already happened;
//       here it means rustfmt failed, usually because of a syntax error)
//
// Written in Node so the same script works on Windows and macOS.

import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";

const input = JSON.parse(readFileSync(0, "utf8") || "{}");
const filePath = input.tool_input?.file_path ?? "";

if (!filePath.endsWith(".rs")) {
  process.exit(0);
}

const projectDir = process.env.CLAUDE_PROJECT_DIR || input.cwd || process.cwd();
const result = spawnSync("cargo", ["fmt", "--all"], { cwd: projectDir, encoding: "utf8" });

if (result.error) {
  process.stderr.write(`format hook: could not run cargo fmt: ${result.error.message}\n`);
  process.exit(2);
}
if (result.status !== 0) {
  process.stderr.write(`cargo fmt failed (probably a syntax error):\n${result.stderr}`);
  process.exit(2);
}
process.exit(0);
