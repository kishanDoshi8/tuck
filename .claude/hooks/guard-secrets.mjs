// PreToolUse hook: block shell commands that touch vaults, env files or private/.
//
// When it runs: before Claude's Bash or PowerShell tool runs a command (see
// the "matcher" in .claude/settings.json).
// Why: the deny rules in settings.json only cover Claude's file tools
// (Read/Edit/Write). Without this hook, `cat scratch.kdbx` or
// `Get-Content .env` in a shell would get around them.
// Input: JSON on stdin, e.g. { "tool_name": "Bash", "tool_input": { "command": "..." }, ... }
// Exit codes:
//   0 = command may run
//   2 = command is blocked; stderr is shown to Claude
//
// This is a guard against mistakes, not a sandbox: a determined command can
// still build the file name at runtime (e.g. with globs like `*.kd*`).

import { readFileSync } from "node:fs";

const input = JSON.parse(readFileSync(0, "utf8") || "{}");
const command = input.tool_input?.command ?? "";

const rules = [
  // KeePass vaults and their backups (scratch.kdbx, *.kdbx.bak).
  [/\.kdbx/i, "KeePass vault files (*.kdbx)"],
  // .env, .env.local, .envrc ... The lookbehind skips `process.env` and
  // PowerShell's `$env:`, which are not files.
  [/(?<![\w$])\.env/i, "environment files (.env*)"],
  // A path segment named private, e.g. private/notes or C:\x\private\y.
  [/(^|[\\/\s"'=])private[\\/]/i, "the private/ folder"],
];

for (const [pattern, what] of rules) {
  if (pattern.test(command)) {
    process.stderr.write(
      `Blocked by .claude/hooks/guard-secrets.mjs: this command touches ${what}. ` +
        "Project rules forbid reading, printing or creating real credentials. " +
        "Do not work around this; ask the user if you think the command is safe.\n",
    );
    process.exit(2);
  }
}

process.exit(0);
