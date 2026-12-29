// The Settings page: its sections, and switches that flip when their row is
// clicked. The Tauri bridge is stubbed with fake settings.
const { chromium } = require("playwright");

const stub = () => {
  window.__calls = [];
  const settings = { hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J", notesHotkey: "Ctrl+Alt+N", hotkeyError: null,
    warnings: [], unlockPreset: "balanced", showKeyTips: true, startWithWindows: true, readSelection: true,
    enterPastes: false, theme: "system", notesFormatting: true, vaultPath: "C:\\fake\\vault-file", notesPath: "C:\\fake\\notes",
    runningVaultPath: "C:\\fake\\vault-file", helloAvailable: true, clipboardClearSeconds: 30, clipboardClearChoices: [10, 15, 30, 60, 120, 300],
    deleteExpiredDays: null, deleteExpiredChoices: [1, 7, 30, 90] };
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
        case "set_theme": settings.theme = args.theme; return null;
        case "set_vault_path": settings.vaultPath = args.path; return null;
        case "set_notes_path": settings.notesPath = args.path; return null;
        case "pick_vault_file": return "C:\\fake\\picked\\vault-file";
        case "pick_folder": return args.purpose === "notes" ? "C:\\fake\\picked-notes" : "D:\\fake\\synced";
        case "move_vault":
          settings.vaultPath = settings.runningVaultPath = `${args.folder}\\vault-file`;
          return { path: settings.vaultPath, left: [] };
        case "set_clipboard_clear": settings.clipboardClearSeconds = args.seconds; return null;
        // Two fake items expired 10 days ago: due with 1 or 7 days, not with 30 or 90.
        case "expired_count": return args.days <= 10 ? 2 : 0;
        case "set_delete_expired":
          settings.deleteExpiredDays = args.days;
          return args.days !== null && args.days <= 10 ? 2 : 0;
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

  const theme = page.getByLabel("Theme", { exact: true });
  check("the theme follows Windows at first", (await theme.inputValue()) === "system"
    && (await theme.locator("option").allInnerTexts()).join() === "Same as Windows,Light,Dark");
  await theme.selectOption("light");
  await page.waitForTimeout(100);
  const themes = await page.evaluate(() => window.__calls.filter(([c]) => c === "set_theme").map(([, a]) => a.theme));
  check("choosing a theme saves it", themes.join() === "light" && (await theme.inputValue()) === "light");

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

  const deleteRow = page.locator(".setting", { hasText: "Delete expired items" });
  const deleteSwitch = page.getByRole("switch", { name: "Delete expired items" });
  const deleteCalls = () => page.evaluate(() => window.__calls.filter(([c]) => c === "set_delete_expired").map(([, a]) => a.days));
  check("deleting expired items starts off, with no days shown",
    !(await deleteSwitch.isChecked()) && (await page.getByLabel("Days after expiry").count()) === 0);
  await deleteSwitch.click();
  await page.waitForTimeout(100);
  check("turning it on counts first and asks", (await deleteRow.innerText()).includes("2 items expired more than 7 days ago")
    && (await deleteCalls()).length === 0);
  await deleteRow.getByRole("button", { name: "Cancel" }).click();
  await page.waitForTimeout(100);
  check("Cancel leaves it off", !(await deleteSwitch.isChecked()) && (await deleteCalls()).length === 0);
  await deleteSwitch.click();
  await page.waitForTimeout(100);
  await deleteRow.getByRole("button", { name: "Delete and turn on" }).click();
  await page.waitForTimeout(100);
  check("confirming turns it on and says what it deleted", (await deleteCalls()).join() === "7"
    && (await deleteSwitch.isChecked()) && (await deleteRow.innerText()).includes("Deleted 2 expired items."));
  const daysBox = page.getByLabel("Days after expiry");
  check("the days offered", (await daysBox.locator("option").allInnerTexts()).join() === "1 day after,7 days after,30 days after,90 days after");
  await daysBox.selectOption("30");
  await page.waitForTimeout(100);
  check("a choice with nothing due applies without asking", (await deleteCalls()).join() === "7,30"
    && (await daysBox.inputValue()) === "30");
  await deleteSwitch.click();
  await page.waitForTimeout(100);
  check("turning it off saves off", (await deleteCalls()).join() === "7,30," && !(await deleteSwitch.isChecked()));

  const notes = page.getByLabel("Notes folder", { exact: true });
  await page.getByRole("button", { name: "Choose the notes folder" }).click();
  await page.waitForTimeout(100);
  check("Choose… sets the notes folder picked", (await notes.inputValue()) === "C:\\fake\\picked-notes");

  const vaultRow = page.locator(".setting", { hasText: "Vault file" });
  await vaultRow.getByRole("button", { name: "Move…" }).click();
  check("Move… asks first, naming the folder", (await vaultRow.innerText()).includes("D:\\fake\\synced?"));
  const movedBefore = await page.evaluate(() => window.__calls.filter(([c]) => c === "move_vault").length);
  check("nothing moves before Move", movedBefore === 0);
  await vaultRow.getByRole("button", { name: "Move", exact: true }).click();
  await page.waitForTimeout(100);
  check("Move moves it there and says so", (await vaultRow.innerText()).includes("Moved to D:\\fake\\synced\\vault-file")
    && (await page.getByLabel("Vault file", { exact: true }).inputValue()) === "D:\\fake\\synced\\vault-file"
    && (await page.locator(".restart").count()) === 0);

  const vault = page.getByLabel("Vault file", { exact: true });
  const save = page.locator(".setting", { hasText: "Vault file" }).getByRole("button", { name: "Save" });
  check("Save is off until the path changes", await save.isDisabled());
  await vault.fill("C:\\fake\\other-vault-file");
  await save.click();
  await page.waitForTimeout(100);
  check("a new vault path offers a restart", (await page.locator(".restart").innerText()).includes("until it restarts"));
  check("and Move… waits for the restart", await vaultRow.getByRole("button", { name: "Move…" }).isDisabled());

  await page.getByRole("button", { name: "Choose the vault file" }).click();
  await page.waitForTimeout(100);
  const chosen = await page.evaluate(() => window.__calls.filter(([c]) => c === "set_vault_path").map(([, a]) => a.path));
  check("Choose… sets the vault file picked", chosen.at(-1) === "C:\\fake\\picked\\vault-file"
    && (await vault.inputValue()) === "C:\\fake\\picked\\vault-file");

  if (shots) await page.screenshot({ path: `${shots}/settings-dark.png`, fullPage: true });
  await browser.close();
  process.exit(failed ? 1 : 0);
})();
