// The save box with a value selected in another app: it says where the value
// came from and never asks to clear the clipboard. Tauri bridge stubbed, fake
// values only.
const { chromium } = require("playwright");

const stub = () => {
  window.__calls = [];
  window.__saved = null;
  const callbacks = {};
  let id = 0;
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "popup" }, currentWebview: { windowLabel: "popup", label: "popup" } },
    transformCallback: (cb) => { id += 1; callbacks[id] = cb; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      window.__calls.push(cmd);
      switch (cmd) {
        case "status":
          return { state: "unlocked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J",
            notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: "save", showKeyTips: false, quickUnlock: false };
        case "plugin:event|listen": return args.handler;
        case "start_value": return { text: "203.0.113.7", source: "selection" };
        case "check_save": {
          const key = args.input.trim() || null;
          return { key, error: null, kind: "ip", secret: false, expiry: null, expiryDate: null, aliases: [],
            existing: null, suggestions: [] };
        }
        case "save_item":
          window.__saved = args;
          return { key: args.input.trim(), clipboardNote: null };
        default: return null;
      }
    },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
};

const shots = process.argv[3];
let failed = 0;
const check = (name, ok) => { if (!ok) failed += 1; console.log(`${ok ? "PASS" : "FAIL"}  ${name}`); };

(async () => {
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 640, height: 440 }, deviceScaleFactor: 2, colorScheme: "dark" });
  await page.addInitScript(stub);
  page.on("pageerror", (e) => { if (!e.message.includes("unregisterListener")) { failed += 1; console.log("pageerror", e.message); } });
  await page.goto(process.argv[2]);
  await page.getByLabel("Key to save the value under").waitFor();
  await page.waitForTimeout(200);
  const label = () => page.locator(".view:not([hidden]) .field-source").innerText();

  check("the selected text is the value", (await page.locator(".view:not([hidden]) .value-preview").innerText()).includes("203.0.113.7"));
  check("labelled from selection", (await label()) === "from selection");
  if (shots) await page.screenshot({ path: `${shots}/save-selection-dark.png` });

  await page.keyboard.type("acme.staging.db_host");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(200);
  const saved = await page.evaluate(() => window.__saved);
  check("saved without clearing the clipboard", saved?.value === "203.0.113.7" && saved?.fromClipboard === false);
  await browser.close();
  process.exit(failed ? 1 : 0);
})();
