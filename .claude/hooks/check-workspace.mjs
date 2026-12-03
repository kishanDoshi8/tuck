// Stop hook: lint and test the workspace when Claude finishes a task.
//
// When it runs: each time Claude is about to end its turn.
// Input: JSON on stdin, including "stop_hook_active" (true if Claude is
// already continuing because this hook blocked it once).
// Exit codes:
//   0 = all good, Claude may stop
//   2 = Claude may NOT stop yet; stderr is fed back to Claude, which must
//       report the failures to you (and fix them if they are in scope)
//
// Loop guard: if stop_hook_active is true we already blocked once this
// turn, so we report again but let Claude stop instead of looping forever.

import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";

const MAX_LINES = 80; // keep feedback short; the end of cargo output has the summary

const input = JSON.parse(readFileSync(0, "utf8") || "{}");
const projectDir = process.env.CLAUDE_PROJECT_DIR || input.cwd || process.cwd();

const checks = [
  ["clippy", ["clippy", "--workspace", "--all-targets", "--quiet", "--", "-D", "warnings"]],
  ["tests", ["test", "--workspace", "--quiet"]],
];

const failures = [];
for (const [name, args] of checks) {
  const result = spawnSync("cargo", args, { cwd: projectDir, encoding: "utf8" });
  if (result.error) {
    failures.push(`${name}: could not run cargo: ${result.error.message}`);
    continue;
  }
  if (result.status !== 0) {
    const lines = `${result.stdout}\n${result.stderr}`.trim().split(/\r?\n/);
    failures.push(`--- cargo ${args[0]} failed ---\n${lines.slice(-MAX_LINES).join("\n")}`);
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
