// Changing the master password in Settings, with the Tauri bridge stubbed. Fake passwords only.
const { chromium } = require("playwright");

const stub = () => {
  window.__changes = [];
  window.__leftBackups = [];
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
        case "list_items":
          return { filters: [], items: [{ key: "home.router.ip", highlights: [[], [], []], kind: "ip", secret: false, expired: false }] };
        case "get_settings":
          return { hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J", notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [],
            unlockPreset: "balanced", showKeyTips: true, startWithWindows: true, vaultPath: "C:\\fake\\vault-file",
            notesPath: "C:\\fake\\notes", runningVaultPath: "C:\\fake\\vault-file", helloAvailable: true, clipboardClearSeconds: 30, clipboardClearChoices: [10, 15, 30, 60, 120, 300],
    deleteExpiredDays: null, deleteExpiredChoices: [1, 7, 30, 90] };
        case "change_password":
          window.__changes.push(args);
          await new Promise((resolve) => setTimeout(resolve, 150));
          if (args.currentPassword !== "fake-password-123") throw { code: "wrongPassword", message: "wrong master password" };
          return window.__leftBackups;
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
  const row = page.locator(".setting", { hasText: "Master password" });
  check("the row warns that the password cannot be recovered",
    (await row.locator(".setting-help").innerText()).includes("cannot be recovered"));
  check("the form is closed until asked for", (await page.locator(".password-form").count()) === 0);
  await row.getByRole("button", { name: "Change…" }).click();
  const form = page.locator(".password-form");
  await form.waitFor();
  const field = (name) => form.getByLabel(name, { exact: true });
  const button = form.getByRole("button");
  const message = () => form.locator(".password-done, .status-error").innerText().catch(() => "");
  const changes = () => page.evaluate(() => window.__changes.length);
  const fill = async (current, next, repeat) => {
    await field("Current").fill(current);
    await field("New").fill(next);
    await field("Repeat new").fill(repeat);
  };

  check("password fields are masked", (await field("New").getAttribute("type")) === "password");

  await button.click();
  check("empty fields are refused without a call", (await message()).includes("Type the current password") && (await changes()) === 0);

  await fill("fake-password-123", "fake-password-456", "fake-password-789");
  await button.click();
  check("a mismatched repeat is refused without a call", (await message()) === "The new passwords do not match." && (await changes()) === 0);

  await fill("fake-password-123", "fake-password-123", "fake-password-123");
  await button.click();
  check("the same password is refused", (await message()).includes("same as the current") && (await changes()) === 0);

  await fill("fake-wrong-password", "fake-password-456", "fake-password-456");
  await button.click();
  check("the button says it is working", (await button.innerText()) === "Changing…" && (await button.isDisabled()));
  await page.waitForTimeout(250);
  check("a wrong current password is reported", (await message()) === "The current password is wrong.");
  check("the typed passwords stay after a failure", (await field("New").inputValue()) === "fake-password-456");

  await field("Current").fill("fake-password-123");
  await button.click();
  await page.waitForTimeout(250);
  check("the change is confirmed", (await message()) === "Master password changed.");
  check("the fields are cleared", (await field("Current").inputValue()) === "" && (await field("Repeat new").inputValue()) === "");
  check("the passwords are sent once", JSON.stringify(await page.evaluate(() => window.__changes[1])) ===
    JSON.stringify({ currentPassword: "fake-password-123", newPassword: "fake-password-456" }));
  if (shots) await page.screenshot({ path: `${shots}/settings-password-dark.png` });

  // Old backups that could not be deleted (fake path, no real file).
  await page.evaluate(() => { window.__leftBackups = ["C:\\fake\\vault-file.backup-2"]; });
  await fill("fake-password-123", "fake-password-789", "fake-password-789");
  await button.click();
  await page.waitForTimeout(250);
  const text = await message();
  check("old backups that could not be deleted are listed", text.includes("could not be deleted") && text.includes("backup-2"));

  await browser.close();
  process.exit(failed ? 1 : 0);
})();
