// Records docs/demo.gif, the demo at the top of the README: a password from a
// chat is saved, and three weeks later found and pasted. The real popup in
// Chromium, with the Tauri bridge stubbed, over a mock chat and login form.
// All data is fake. results.json holds tuck-core's own answers for everything
// typed here, so changing a key or a query means computing them again.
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
            notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: window.top.popupMode, showKeyTips: false,
            notesFormatting: true, enterPastes: false, quickUnlock: false };
        case "plugin:event|listen": return args.handler;
        case "search": {
          const found = results.search[args.query];
          if (!found) throw new Error(`No recorded results for "${args.query}"`);
          return found;
        }
        case "start_value": return { text: "fake-password-789", source: "selection" };
        case "check_save": {
          const found = results.save[args.input];
          if (!found) throw new Error(`No recorded check for "${args.input}"`);
          return found;
        }
        case "save_item": window.top.__saved = args.input; return { key: args.input, clipboardNote: null };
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

  /** Presses the hotkey in the caption, then waits for the popup's input. */
  async function open(mode, before, letter, label) {
    const caption = [...before, ["Ctrl"], ["Alt"], [letter]];
    await scene("caption", caption);
    await hold(1100);
    await scene("caption", caption, true);
    await hold(350);
    await scene("open", mode);
    const box = label ? popup.getByLabel(label, { exact: true }) : popup.locator(".palette input").first();
    await box.waitFor();
    await box.focus();
    await page.waitForTimeout(150); // the stubbed first answer and one render
  }

  /** Types `text`, one frame per letter except those in `skip`. */
  async function type(text, ms, skip = []) {
    for (const [index, letter] of [...text].entries()) {
      await page.keyboard.type(letter);
      await page.waitForTimeout(60); // the stubbed answer and one render
      if (!skip.includes(index)) await hold(ms);
    }
  }

  await scene("caption", ["You'll need this again in three weeks."]);
  await hold(2600);
  for (const letters of [4, 9, 13, 17]) {
    await scene("select", letters);
    await hold(90);
  }
  await open("save", ["Select it. Press"], "J");
  await scene("caption", ["Give it a name."]);
  await hold(800);
  // A dot, and "db_pass", show for one letter what the next letter takes back
  // (an unfinished name, a masked value); at this speed that only flickers.
  await type("acme.staging.db_password", 100, [4, 12, 19]);
  await hold(1000);
  await page.keyboard.press("Enter");
  await page.waitForFunction(() => window.__saved === "acme.staging.db_password");
  await scene("close");
  await scene("select", 0);
  await scene("caption", ["Saved. Back to work."]);
  await hold(1500);

  await scene("caption", []);
  await scene("show", "later");
  await hold(1500);

  await scene("show", "login");
  await scene("caption", ["Now, which chat was that in?"]);
  await hold(2000);
  await open("find", ["Press"], "K", "Search");
  await popup.locator(".results li").first().waitFor();
  await scene("caption", ["Type what you remember."]);
  await hold(900);
  await type("stag db", 190);
  const top = (await popup.locator(".results li.selected .row-main").innerText()).split("\n")[0];
  if (!top.startsWith("acme.staging.db_password")) throw new Error(`Expected the saved item first, got ${top}`);
  await hold(700);
  await scene("caption", [["Shift"], ["Enter"], "pastes it."]);
  await hold(1200);
  await scene("caption", [["Shift"], ["Enter"], "pastes it."], true);
  await hold(300);
  await page.keyboard.press("Shift+Enter");
  await page.waitForFunction(() => window.__pasted === "acme.staging.db_password");
  await scene("close");
  await scene("paste");
  await hold(700);
  await scene("connected");
  await scene("caption", ["You're in."]);
  await hold(2200);

  const gif = encodeGif(frames);
  writeFileSync(target, gif);
  const seconds = frames.reduce((sum, frame) => sum + frame.ms, 0) / 1000;
  console.log(`${target}: ${frames.length} frames, ${seconds.toFixed(1)} s, ${Math.round(gif.length / 1024)} kB`);
} finally {
  await browser.close();
  await server.close();
}
