// Records docs/demo.gif, the search-and-paste demo at the top of the README:
// the real popup in Chromium, with the Tauri bridge stubbed, over a mock editor.
// All data is fake. results.json holds tuck-core's own search results for every
// query typed here, so changing a query or an item means computing them again.
//
//   npm run demo                      write docs/demo.gif
//   npm run demo -- --frames dir      also save each frame as a PNG
//
// Uses Playwright's Chromium; set DEMO_CHANNEL=msedge to use the installed Edge.
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";
import { createServer } from "vite";
import { decodePng, encodeGif } from "./gif.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");
const target = join(root, "..", "docs", "demo.gif");
const at = process.argv.indexOf("--frames");
const framesDir = at > 0 ? resolve(process.argv[at + 1] ?? "frames") : null;
if (framesDir) mkdirSync(framesDir, { recursive: true });

const stub = (results) => {
  let id = 0;
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "popup" }, currentWebview: { windowLabel: "popup", label: "popup" } },
    transformCallback: () => { id += 1; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      switch (cmd) {
        case "status":
          return { state: "unlocked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J",
            notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: "find", showKeyTips: false,
            notesFormatting: true, enterPastes: false, quickUnlock: false };
        case "plugin:event|listen": return args.handler;
        case "search": {
          const found = results[args.query];
          if (!found) throw new Error(`No recorded results for "${args.query}"`);
          return found;
        }
        case "paste_value": window.top.__pasted = args.key; return null;
        default: return null;
      }
    },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
};

const server = await createServer({ root, logLevel: "error", server: { port: 0, strictPort: false, host: "127.0.0.1" } });
await server.listen();
const browser = await chromium.launch({ channel: process.env.DEMO_CHANNEL, args: ["--disable-lcd-text"] });
try {
  const page = await browser.newPage({ viewport: { width: 960, height: 600 }, deviceScaleFactor: 1.5, colorScheme: "dark" });
  await page.addInitScript(stub, JSON.parse(readFileSync(join(here, "results.json"), "utf8")));
  await page.goto(`${server.resolvedUrls.local[0]}tests/demo/scene.html`);

  const frames = [];
  const hold = async (ms) => {
    const png = await page.screenshot({ animations: "disabled" });
    if (framesDir) writeFileSync(join(framesDir, `${String(frames.length).padStart(2, "0")}.png`), png);
    frames.push({ ...decodePng(png), ms });
  };
  const scene = (name, ...args) => page.evaluate(([n, a]) => window.scene[n](...a), [name, args]);
  const popup = page.frameLocator("iframe");

  /** One round: open the popup, type the query, paste the first result. */
  async function find({ line, query, caption, key, value }) {
    await scene("caption", ["Ctrl", "Alt", "K"], "from any app");
    await hold(700);
    await scene("open");
    const box = popup.getByLabel("Search", { exact: true });
    await box.waitFor();
    await popup.locator(".results li").first().waitFor();
    await box.focus();
    await hold(700);
    await scene("caption", [], caption);
    for (const letter of query) {
      await page.keyboard.type(letter);
      await page.waitForTimeout(60); // the stubbed search and one render
      await hold(130);
    }
    const top = (await popup.locator(".results li.selected .row-main").innerText()).split("\n")[0];
    if (!top.startsWith(key)) throw new Error(`Expected ${key} first, got ${top}`);
    await hold(900);
    await scene("caption", ["Shift", "Enter"], "to paste it");
    await hold(900);
    await page.keyboard.press("Shift+Enter");
    await page.waitForFunction((wanted) => window.__pasted === wanted, key);
    await scene("close");
    await scene("paste", line, value);
    await scene("caption", [], "Pasted.");
    await hold(1100);
  }

  await scene("cursor", "STRIPE_SECRET_KEY");
  await scene("caption", [], "Need that test key again?");
  await hold(1300);
  await find({ line: "STRIPE_SECRET_KEY", query: "stripe sec", caption: "A few letters find it",
    key: "stripe.test.secret_key", value: "fake-stripe-test-key-123" });
  await scene("cursor", "DB_ADDRESS");
  await find({ line: "DB_ADDRESS", query: "host pg", caption: "Words in any order",
    key: "postgres.local.host", value: "192.0.2.10:5432" });
  await scene("caption", [], "One hotkey to save. A few letters to find.");
  await hold(2000);

  const gif = encodeGif(frames);
  writeFileSync(target, gif);
  const seconds = frames.reduce((sum, frame) => sum + frame.ms, 0) / 1000;
  console.log(`${target}: ${frames.length} frames, ${seconds.toFixed(1)} s, ${Math.round(gif.length / 1024)} kB`);
} finally {
  await browser.close();
  await server.close();
}
