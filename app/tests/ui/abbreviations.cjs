// The abbreviation table editor (docs/decisions/0011): adding a row, a
// refused duplicate, turning off a secret built-in row, copying one, Try a
// word, and leaving with unsaved changes. The Tauri bridge is stubbed; the
// stub checks duplicates the way Rust does, enough for the page's handling.
const { chromium } = require("playwright");

const stub = () => {
  window.__saves = [];
  const settings = { hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J", notesHotkey: "Ctrl+Alt+N", hotkeyError: null,
    warnings: [], unlockPreset: "balanced", showKeyTips: true, startWithWindows: true, readSelection: true,
    enterPastes: false, notesFormatting: true, vaultPath: "C:\\fake\\vault-file", notesPath: "C:\\fake\\notes",
    runningVaultPath: "C:\\fake\\vault-file", helloAvailable: true, clipboardClearSeconds: 30, clipboardClearChoices: [10, 15, 30, 60, 120, 300],
    deleteExpiredDays: null, deleteExpiredChoices: [1, 7, 30, 90] };
  const builtIn = [
    { id: "password", shorts: ["pw", "pwd", "pass"], expansions: ["password"], secret: true },
    { id: "email", shorts: ["em"], expansions: ["email"], secret: false },
    { id: "environment", shorts: ["env"], expansions: ["environment"], secret: false },
  ];
  let stored = { off: [], rows: [], known: ["password", "email"] };
  let id = 0;
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "manage" }, currentWebview: { windowLabel: "manage", label: "manage" } },
    transformCallback: () => { id += 1; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      switch (cmd) {
        case "status":
          return { state: "unlocked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J",
            notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: "search", showKeyTips: false, quickUnlock: false };
        case "plugin:event|listen": return args.handler;
        case "list_items": return { filters: [], items: [] };
        case "get_settings": return { ...settings };
        case "abbreviation_table":
          return {
            builtIn: builtIn.map((row) => ({ ...row, on: !stored.off.includes(row.id), new: !stored.known.includes(row.id) })),
            rows: stored.rows,
            unreadable: false,
          };
        case "save_abbreviations": {
          const { off, rows } = args.table;
          window.__saves.push(args.table);
          const taken = builtIn.filter((row) => !off.includes(row.id)).flatMap((row) => row.shorts);
          const problems = [];
          rows.forEach((row, index) => {
            const dup = row.shorts.find((short) => taken.includes(short));
            if (dup) problems.push({ row: index, message: `“${dup}” is already in the built-in row for password` });
            taken.push(...row.shorts);
          });
          if (problems.length === 0) stored = { off, rows, known: builtIn.map((row) => row.id) };
          return problems;
        }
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
  const page = await browser.newPage({ viewport: { width: 1000, height: 820 }, colorScheme: "dark" });
  await page.addInitScript(stub);
  page.on("pageerror", (e) => { if (!e.message.includes("unregisterListener")) { failed += 1; console.log("pageerror", e.message); } });
  await page.goto(process.argv[2]);
  await page.getByRole("button", { name: "Settings" }).click();
  await page.locator(".setting", { hasText: "Abbreviations" }).getByRole("button", { name: "Edit…" }).click();
  await page.locator(".built-in-row").first().waitFor();
  const saves = () => page.evaluate(() => window.__saves.splice(0));
  const status = () => page.locator(".action-bar .action-text").innerText();

  check("built-in rows are listed", (await page.locator(".built-in-row").count()) === 3);
  check("a row added in a newer version is marked new",
    (await page.locator(".built-in-row", { hasText: "environment" }).locator(".badge-new").count()) === 1
    && (await page.locator(".badge-new").count()) === 1);

  // Add a row from the keyboard: Enter moves from field to field.
  await page.getByRole("button", { name: "Add row" }).click();
  await page.keyboard.type("STG, stage");
  await page.keyboard.press("Enter");
  await page.keyboard.type("staging");
  check("Try a word reads the unsaved row", await (async () => {
    await page.getByLabel("Try a word").fill("stage");
    return (await page.locator(".try-result").innerText()).startsWith("Your row: stage also finds stg, staging");
  })());
  await page.keyboard.press("Control+s");
  await page.waitForTimeout(150);
  let sent = await saves();
  check("Ctrl+S saves the row, lowercased and split", sent.length === 1
    && JSON.stringify(sent[0].rows) === JSON.stringify([{ shorts: ["stg", "stage"], expansions: ["staging"], secret: false }]));
  check("saving says so and clears the new marker", (await status()).startsWith("Saved")
    && (await page.locator(".badge-new").count()) === 0);

  // A duplicate short form is refused with the reason on the row.
  await page.getByRole("button", { name: "Add row" }).click();
  await page.keyboard.type("pw");
  await page.keyboard.press("Enter");
  await page.keyboard.type("passwort");
  await page.getByRole("button", { name: /^Save/ }).click();
  await page.waitForTimeout(150);
  check("a duplicate is refused on its row", (await page.locator(".own-row.invalid .row-problem").innerText())
    .includes("already in the built-in row") && (await status()).includes("needs a change"));
  if (shots) await page.screenshot({ path: `${shots}/abbreviations-dark.png`, fullPage: true });

  // Turning off a secret built-in row asks first; then the duplicate is fine.
  const password = page.locator(".built-in-row", { hasText: "password" });
  await password.getByRole("switch").click();
  check("turning off a secret row asks first", (await password.innerText()).includes("saved unmasked")
    && (await password.getByRole("switch").isChecked()));
  await password.getByRole("button", { name: "Turn off" }).click();
  check("then it turns off", !(await password.getByRole("switch").isChecked()));
  await saves();
  await page.keyboard.press("Control+s");
  await page.waitForTimeout(150);
  sent = await saves();
  check("the row saves once the built-in row is off", sent.length === 1 && sent[0].off.includes("password")
    && (await page.locator(".own-row.invalid").count()) === 0);

  // Copy to my rows: the built-in row turns off and an editable copy is added.
  const email = page.locator(".built-in-row", { hasText: "email" });
  await email.getByRole("button", { name: "Copy to my rows" }).click();
  const rows = page.locator(".own-row");
  check("copying adds an editable row and turns the built-in one off",
    (await rows.count()) === 3 && (await rows.nth(2).locator("input").first().inputValue()) === "em"
    && !(await email.getByRole("switch").isChecked()));

  // Esc with unsaved changes asks; Discard goes back to Settings.
  await page.locator("h1").click();
  await page.keyboard.press("Escape");
  check("Esc with unsaved changes asks first", (await status()).includes("without saving"));
  await page.getByRole("button", { name: "Discard" }).click();
  await page.locator(".settings-section h2").first().waitFor();
  check("Discard goes back to Settings", (await page.locator(".page-title").innerText()) === "Settings");

  await browser.close();
  process.exit(failed ? 1 : 0);
})();
