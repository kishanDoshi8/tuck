// Learning from picks in Search (docs/decisions/0009): a learned item shows
// why it is on top, and using a result sends the query so a pick is
// recorded. The Tauri bridge is stubbed with fake data.
const { chromium } = require("playwright");

const stub = () => {
  window.__calls = [];
  let id = 0;
  const items = [
    { key: "postgres.local.password", highlights: [[], [], []], kind: "text", secret: true, expired: false,
      preview: null, pickedFor: "db" },
    { key: "postgres.prod.password", highlights: [[], [], []], kind: "text", secret: true, expired: false,
      preview: null, pickedFor: null },
  ];
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "popup" }, currentWebview: { windowLabel: "popup", label: "popup" } },
    transformCallback: () => { id += 1; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      if (cmd === "copy" || cmd === "paste_value") window.__calls.push([cmd, args]);
      switch (cmd) {
        case "status":
          return { state: "unlocked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J",
            notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: "find", showKeyTips: false,
            notesFormatting: true, enterPastes: false, quickUnlock: false };
        case "plugin:event|listen": return args.handler;
        case "search": return { items: args.query ? items : [], close: [], filters: [] };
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
  const page = await browser.newPage({ viewport: { width: 640, height: 440 }, colorScheme: "dark" });
  await page.addInitScript(stub);
  page.on("pageerror", (e) => { if (!e.message.includes("unregisterListener")) { failed += 1; console.log("pageerror", e.message); } });
  await page.goto(process.argv[2]);
  const box = page.getByLabel("Search", { exact: true });
  await box.waitFor();
  await box.fill("db");
  await page.locator(".results li").first().waitFor();
  await page.waitForTimeout(150);

  const rows = page.locator(".results li");
  check("the learned item says what it was picked for", (await rows.nth(0).locator(".picked").innerText()) === "picked for db");
  check("other items have no marker", (await rows.nth(1).locator(".picked").count()) === 0);
  if (shots) await page.screenshot({ path: `${shots}/picks-dark.png` });

  const calls = () => page.evaluate(() => window.__calls.splice(0));
  await page.keyboard.press("Control+Enter");
  let sent = await calls();
  check("copying a result sends the query", sent.length === 1 && sent[0][0] === "copy" && sent[0][1].query === "db");
  await page.keyboard.press("Shift+Enter");
  sent = await calls();
  check("pasting a result sends the query", sent.length === 1 && sent[0][0] === "paste_value" && sent[0][1].query === "db");

  await browser.close();
  process.exit(failed ? 1 : 0);
})();
