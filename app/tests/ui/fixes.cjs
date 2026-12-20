// Checks for the v0.3.0 frontend fixes, with the Tauri bridge stubbed. Fake values only.
const { chromium } = require("playwright");

const stub = (label) => {
  window.__calls = [];
  window.__args = [];
  window.__writes = [];
  const callbacks = {};
  let id = 0;
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label }, currentWebview: { windowLabel: label, label } },
    transformCallback: (cb) => { id += 1; callbacks[id] = cb; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      window.__calls.push(cmd);
      window.__args.push([cmd, args]);
      switch (cmd) {
        case "status":
          return { state: "unlocked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J",
            notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: window.__mode ?? "notes", showKeyTips: false, quickUnlock: false };
        case "plugin:event|listen": return args.handler;
        case "open_notes": return { folder: "C:\\fake\\notes", synced: false, note: { name: "n.md", text: "Steps\n",
          format: { crlf: false, bom: false }, stamp: { modifiedUs: 1, len: 1 }, readOnly: false, problem: null } };
        case "write_note": window.__writes.push(args.text); return { name: "n.md", stamp: { modifiedUs: 2, len: 1 }, keptOther: null };
        case "check_paste": {
          // The secret answers slowly, so the plain paste after it answers first.
          const secret = args.text.includes("PASSWORD=");
          await new Promise((done) => setTimeout(done, secret ? 400 : 10));
          return secret ? { value: args.text.trim(), kind: "env" } : null;
        }
        case "start_value": return { text: "fake-password-123", source: "clipboard" };
        case "check_save": {
          const key = args.input.replace(/^[*!]\s*/, "").trim() || null;
          return { key, error: null, kind: "text", secret: true, expiry: null, expiryDate: null, aliases: [],
            existing: key === "acme.staging.secret" ? { key, preview: null } : null,
            suggestions: key && !key.includes(".") ? [{ key: "acme.staging.", note: "2 items", kind: "parent" }, { key: "acme.prod.", note: "1 item", kind: "parent" }] : [] };
        }
        case "get_settings":
          return { hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J", notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [],
            unlockPreset: "balanced", showKeyTips: true, startWithWindows: true, vaultPath: "C:\\fake\\vault-file",
            notesPath: "C:\\fake\\notes", runningVaultPath: "C:\\fake\\vault-file", helloAvailable: false, clipboardClearSeconds: 30, clipboardClearChoices: [10, 15, 30, 60, 120, 300],
    deleteExpiredDays: null, deleteExpiredChoices: [1, 7, 30, 90] };
        case "list_items": return { filters: [], items: [] };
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
  const context = await browser.newContext({ viewport: { width: 640, height: 440 }, colorScheme: "dark",
    permissions: ["clipboard-read", "clipboard-write"] });

  // 1. Two quick pastes: a secret, then a plain one that is answered first.
  let page = await context.newPage();
  await page.addInitScript(stub, "popup");
  page.on("pageerror", (e) => { if (!e.message.includes("unregisterListener")) { failed += 1; console.log("pageerror", e.message); } });
  await page.goto(process.argv[2]);
  await page.getByLabel("Note", { exact: true }).waitFor();
  await page.waitForTimeout(150);
  const paste = async (text) => {
    await page.evaluate((t) => navigator.clipboard.writeText(t), text);
    await page.keyboard.press("Control+V");
  };
  await page.keyboard.press("Control+End");
  await paste("DB_PASSWORD=fake-password-123\n");
  await page.waitForTimeout(30);
  await paste("ssh admin@203.0.113.7\n");
  await page.waitForTimeout(1200);
  const writes = await page.evaluate(() => window.__writes);
  check("a plain paste answered first does not save the secret", !writes.some((t) => t.includes("fake-password-123")));
  check("the nudge shows for the secret", (await page.locator(".nudge").count()) === 1);
  await page.keyboard.press("Escape");
  await page.waitForTimeout(100);
  check("Esc keeps it and saves", (await page.evaluate(() => window.__writes)).some((t) => t.includes("fake-password-123")));
  await page.close();

  // 2. Save: clicking a suggestion keeps the * marker; Replaces line is masked.
  page = await context.newPage();
  await page.addInitScript(() => { window.__mode = "save"; });
  await page.addInitScript(stub, "popup");
  await page.goto(process.argv[2]);
  const key = page.getByLabel("Key to save the value under");
  await key.waitFor();
  await key.fill("*acme");
  await page.waitForTimeout(250);
  await page.locator(".suggestions li", { hasText: "acme.prod." }).click();
  check("clicking a suggestion keeps the * marker", (await key.inputValue()) === "*acme.prod.");
  await key.fill("acme.staging.secret");
  await page.waitForTimeout(250);
  const replaces = page.locator(".preview.masked");
  check("the Replaces line of a secret is masked", (await replaces.count()) >= 1);
  await page.close();

  // 3. Settings: a function key alone can be recorded; a letter alone is refused.
  page = await context.newPage();
  await page.setViewportSize({ width: 1000, height: 700 });
  await page.addInitScript(stub, "manage");
  await page.goto(process.argv[2]);
  await page.waitForTimeout(300);
  await page.getByRole("button", { name: /Settings/ }).click();
  await page.waitForTimeout(200);
  const recorder = page.locator("button.hotkey").first();
  await recorder.click();
  await page.keyboard.press("F9");
  await page.waitForTimeout(100);
  const set = await page.evaluate(() => window.__args.filter(([c]) => c === "set_hotkey").map(([, a]) => a));
  check("F9 alone is recorded", set.length === 1 && set[0].hotkey === "F9");
  await recorder.click();
  await page.keyboard.press("k");
  await page.waitForTimeout(100);
  check("a letter alone is refused with a message", (await page.locator(".settings").innerText()).includes("Use Ctrl, Alt or Win"));
  await browser.close();
  process.exit(failed ? 1 : 0);
})();
