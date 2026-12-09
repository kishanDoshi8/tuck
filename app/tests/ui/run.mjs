// Runs the browser tests: serves the frontend with Vite, then drives it in
// Chromium with the Tauri bridge stubbed (each test file has its own stub with
// fake data). Only the frontend is tested here; the Rust side has its own tests.
//
//   npm run test:ui                 all tests
//   npm run test:ui -- pin notes    only these
//   npm run test:ui -- --shots dir  also save screenshots to dir
import { spawn } from "node:child_process";
import { mkdirSync, readdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { createServer } from "vite";

const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
let shots = null;
const wanted = [];
for (let i = 0; i < args.length; i += 1) {
  if (args[i] === "--shots") {
    shots = resolve(args[i + 1] ?? "shots");
    i += 1;
  } else {
    wanted.push(args[i]);
  }
}
if (shots) mkdirSync(shots, { recursive: true });

const all = readdirSync(here).filter((name) => name.endsWith(".cjs")).map((name) => name.slice(0, -4)).sort();
const unknown = wanted.filter((name) => !all.includes(name));
if (unknown.length) {
  console.error(`No such test: ${unknown.join(", ")}. Tests: ${all.join(", ")}`);
  process.exit(2);
}
const tests = wanted.length ? wanted : all;

const server = await createServer({ root: join(here, "..", ".."), logLevel: "error", server: { port: 0, host: "127.0.0.1" } });
await server.listen();
const url = server.resolvedUrls.local[0];

const failed = [];
for (const test of tests) {
  console.log(`\n${test}`);
  // Not spawnSync: the Vite server runs in this process and must keep serving.
  const child = spawn(process.execPath, [join(here, `${test}.cjs`), url, ...(shots ? [shots] : [])], { stdio: "inherit" });
  const status = await new Promise((done) => child.on("close", done));
  if (status !== 0) failed.push(test);
}
await server.close();

console.log(failed.length ? `\nFailed: ${failed.join(", ")}` : `\nAll ${tests.length} passed`);
process.exit(failed.length ? 1 : 0);
