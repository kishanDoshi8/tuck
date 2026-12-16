// Enter and Shift+Enter in Search, with the enter_pastes setting off and on:
// which command runs, and what the legend and the shortcut list say. The
// Tauri bridge is stubbed with fake data.
const { chromium } = require("playwright");

const stub = (enterPastes) => {
  window.__calls = [];
  let id = 0;
  const items = [
    { key: "acme.staging.url", highlights: [[], [], []], kind: "url", secret: false, expired: false, preview: "https://staging.example.com" },
  ];
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "popup" }, currentWebview: { windowLabel: "popup", label: "popup" } },
    transformCallback: () => { id += 1; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      if (cmd === "copy") window.__calls.push(`copy:${args.close}`);
      if (cmd === "paste_value") window.__calls.push("paste");
      switch (cmd) {
        case "status":
          return { state: "unlocked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J",
            notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: "find", showKeyTips: false,
            notesFormatting: true, enterPastes, quickUnlock: false };
        case "plugin:event|listen": return args.handler;
        case "search": return { items, close: [], filters: [] };
        default: return null;
      }
    },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
};

let failed = 0;
const check = (name, ok) => { if (!ok) failed += 1; console.log(`${ok ? "PASS" : "FAIL"}  ${name}`); };

(async () => {
  const browser = await chromium.launch();
  for (const enterPastes of [false, true]) {
    const page = await browser.newPage({ viewport: { width: 640, height: 440 } });
    await page.addInitScript(stub, enterPastes);
    page.on("pageerror", (e) => { if (!e.message.includes("unregisterListener")) { failed += 1; console.log("pageerror", e.message); } });
    await page.goto(process.argv[2]);
    await page.getByLabel("Search", { exact: true }).waitFor();
    await page.waitForTimeout(200);
    const calls = async () => {
      const list = await page.evaluate(() => window.__calls.splice(0));
      return list.join(" ");
    };
    const legend = (await page.locator(".view:not([hidden]) .legend").innerText()).replace(/\s+/g, " ").trim();
    const name = enterPastes ? "Enter pastes" : "default";

    await page.keyboard.press("Enter");
    check(`${name}: Enter ${enterPastes ? "pastes" : "copies and closes"}`, (await calls()) === (enterPastes ? "paste" : "copy:true"));
    await page.keyboard.press("Shift+Enter");
    check(`${name}: Shift+Enter ${enterPastes ? "copies and closes" : "pastes"}`, (await calls()) === (enterPastes ? "copy:true" : "paste"));
    await page.keyboard.press("Control+Enter");
    check(`${name}: Ctrl+Enter copies and keeps the popup open`, (await calls()) === "copy:false");
    check(`${name}: the legend says what Enter and Shift+Enter do`,
      legend.startsWith(enterPastes ? "↵ Paste ⇧ ↵ Copy" : "↵ Copy ⇧ ↵ Paste"));
    check(`${name}: the selected row shows the paste key`,
      (await page.locator("li.selected .row-keys").innerText()).replace(/\s+/g, "") === (enterPastes ? "↵" : "⇧↵"));

    await page.keyboard.press("Control+/");
    const list = await page.getByLabel("Shortcuts").innerText();
    check(`${name}: the shortcut list matches`, enterPastes
      ? list.indexOf("Paste into the window") < list.indexOf("Copy and close")
      : list.indexOf("Copy and close") < list.indexOf("Paste into the window"));
    await page.close();
  }
  await browser.close();
  process.exit(failed ? 1 : 0);
})();
