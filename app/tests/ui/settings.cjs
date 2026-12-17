// The Settings page: its sections, and switches that flip when their row is
// clicked. The Tauri bridge is stubbed with fake settings.
const { chromium } = require("playwright");

const stub = () => {
  window.__calls = [];
  const settings = { hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J", notesHotkey: "Ctrl+Alt+N", hotkeyError: null,
    warnings: [], unlockPreset: "balanced", showKeyTips: true, startWithWindows: true, readSelection: true,
    enterPastes: false, notesFormatting: true, vaultPath: "C:\\fake\\vault-file", notesPath: "C:\\fake\\notes",
    runningVaultPath: "C:\\fake\\vault-file", helloAvailable: true, clipboardClearSeconds: 30, clipboardClearChoices: [10, 15, 30, 60, 120, 300] };
  let id = 0;
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "manage" }, currentWebview: { windowLabel: "manage", label: "manage" } },
    transformCallback: () => { id += 1; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      window.__calls.push([cmd, args]);
      switch (cmd) {
        case "status":
          return { state: "unlocked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J",
            notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: "search", showKeyTips: false, quickUnlock: false };
        case "plugin:event|listen": return args.handler;
        case "list_items": return { filters: [], items: [] };
        case "get_settings": return { ...settings };
        case "set_enter_pastes": settings.enterPastes = args.on; return null;
        case "set_vault_path": settings.vaultPath = args.path; return null;
        case "set_clipboard_clear": settings.clipboardClearSeconds = args.seconds; return null;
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
  const page = await browser.newPage({ viewport: { width: 1000, height: 760 }, colorScheme: "dark" });
  await page.addInitScript(stub);
  page.on("pageerror", (e) => { if (!e.message.includes("unregisterListener")) { failed += 1; console.log("pageerror", e.message); } });
  await page.goto(process.argv[2]);
  await page.getByRole("button", { name: "Settings" }).click();
  await page.locator(".settings-section").first().waitFor();

  const titles = await page.locator(".settings-section h2").allInnerTexts();
  check("sections in order", titles.join(",") === "Hotkeys,Search,Save box,Notes,Security,App");

  const enter = page.getByRole("switch", { name: /Enter pastes/ });
  check("Enter pastes starts off", !(await enter.isChecked()));
  await page.locator(".setting", { hasText: "Enter pastes" }).locator(".setting-help").click();
  await page.waitForTimeout(100);
  const calls = await page.evaluate(() => window.__calls.filter(([c]) => c === "set_enter_pastes").map(([, a]) => a.on));
  check("clicking the row's text turns it on", calls.join() === "true" && (await enter.isChecked()));

  const history = page.locator(".setting", { hasText: "Search history" });
  await history.getByRole("button", { name: "Forget" }).click();
  await page.waitForTimeout(100);
  const forgot = await page.evaluate(() => window.__calls.filter(([c]) => c === "forget_search_history").length);
  check("Forget drops the search history once", forgot === 1);
  check("and says so", (await history.innerText()).includes("Forgotten"));

  const clear = page.getByLabel("Clear the clipboard after");
  check("the clipboard clear time shows the vault's", (await clear.inputValue()) === "30"
    && (await clear.locator("option").allInnerTexts()).join() === "10 s,15 s,30 s,1 min,2 min,5 min");
  await clear.selectOption("120");
  await page.waitForTimeout(100);
  const cleared = await page.evaluate(() => window.__calls.filter(([c]) => c === "set_clipboard_clear").map(([, a]) => a.seconds));
  check("choosing a time saves it", cleared.join() === "120" && (await clear.inputValue()) === "120");

  const vault = page.getByLabel("Vault file", { exact: true });
  const save = page.locator(".setting", { hasText: "Vault file" }).getByRole("button", { name: "Save" });
  check("Save is off until the path changes", await save.isDisabled());
  await vault.fill("C:\\fake\\other-vault-file");
  await save.click();
  await page.waitForTimeout(100);
  check("a new vault path offers a restart", (await page.locator(".restart").innerText()).includes("until it restarts"));

  if (shots) await page.screenshot({ path: `${shots}/settings-dark.png`, fullPage: true });
  await browser.close();
  process.exit(failed ? 1 : 0);
})();
