// Ctrl+R in Save shows the value a save would replace, with the Tauri bridge
// stubbed. Fake values only.
const { chromium } = require("playwright");

const stub = () => {
  window.__calls = [];
  const callbacks = {};
  let id = 0;
  const items = {
    "acme.staging.db_password": { secret: true, value: "fake-password-old\nsecond-line" },
    "acme.staging.api_url": { secret: false, value: "https://staging.example.com/api" },
  };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "popup" }, currentWebview: { windowLabel: "popup", label: "popup" } },
    transformCallback: (cb) => { id += 1; callbacks[id] = cb; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      window.__calls.push(cmd === "reveal" ? `reveal:${args.key}` : cmd);
      switch (cmd) {
        case "status":
          return { state: "unlocked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J",
            notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: "save", showKeyTips: false, quickUnlock: false };
        case "plugin:event|listen": return args.handler;
        case "start_value": return { text: "fake-password-new", source: "clipboard" };
        case "check_save": {
          const key = args.input.trim() || null;
          const item = key && items[key];
          return { key, error: null, kind: "text", secret: true, expiry: null, expiryDate: null, aliases: [],
            existing: item ? { key, preview: item.secret ? null : item.value } : null, suggestions: [] };
        }
        case "reveal": return items[args.key].value;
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
  const legend = () => page.locator(".view:not([hidden]) .legend").innerText().then((t) => t.replace(/\s+/g, " ").trim());
  const replaced = () => page.locator(".existing .preview").innerText();
  const calls = () => page.evaluate(() => window.__calls);

  await page.keyboard.press("Control+r");
  await page.waitForTimeout(100);
  check("Ctrl+R with no existing key reveals nothing", !(await calls()).some((c) => c.startsWith("reveal")));

  await page.keyboard.type("acme.staging.db_password");
  await page.waitForTimeout(200);
  check("the replaced secret is masked", (await replaced()).startsWith("••••"));
  check("legend: Replace, Show old value, Shortcuts", (await legend()) === "Ctrl ↵ Replace Ctrl R Show old value Ctrl / Shortcuts");
  await page.keyboard.press("Control+r");
  await page.waitForTimeout(150);
  check("Ctrl+R shows the whole old value", (await replaced()) === "fake-password-old\nsecond-line" &&
    (await calls()).includes("reveal:acme.staging.db_password"));
  check("then the legend offers Tab again", (await legend()).includes("Edit value") && !(await legend()).includes("Show old value"));
  check("the key field keeps focus", (await page.evaluate(() => document.activeElement?.getAttribute("aria-label"))) === "Key to save the value under");
  if (shots) await page.screenshot({ path: `${shots}/save-replace-revealed-dark.png` });

  await page.keyboard.press("Backspace");
  await page.waitForTimeout(200);
  check("changing the key drops the shown value", (await page.locator(".existing").count()) === 0);
  await page.keyboard.type("d");
  await page.waitForTimeout(200);
  check("and it is masked again on the same key", (await replaced()).startsWith("••••"));

  await page.keyboard.press("Tab");
  await page.keyboard.press("Control+r");
  await page.waitForTimeout(150);
  check("Ctrl+R works from the value editor too", (await replaced()) === "fake-password-old\nsecond-line");
  check("without touching the value", (await page.locator("textarea.value-editor").inputValue()) === "fake-password-new");

  await page.keyboard.press("Tab");
  await page.keyboard.press("Control+a");
  await page.keyboard.type("acme.staging.api_url");
  await page.waitForTimeout(200);
  check("a non-secret shows its preview, and the legend keeps Tab", (await replaced()) === "https://staging.example.com/api" &&
    (await legend()).includes("Edit value"));

  await page.keyboard.press("Control+/");
  check("the shortcut list has it", (await page.locator(".shortcut-list").innerText()).includes("Show the value being replaced"));
  await browser.close();
  process.exit(failed ? 1 : 0);
})();
