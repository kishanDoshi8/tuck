// Drives the popup views in Chromium with the Tauri bridge stubbed: switching,
// kept state, the key sheet, hotkey events and the legends. Fake data only.
const { chromium } = require("playwright");

const stub = (theme) => {
  window.__calls = [];
  window.__saved = [];
  const callbacks = {};
  let id = 0;
  const items = [
    { key: "postgres.local.password", highlights: [[], [], []], kind: "text", secret: true, expired: false, preview: null },
    { key: "acme.staging.url", highlights: [[], [], []], kind: "url", secret: false, expired: false, preview: "https://staging.example.com" },
    { key: "acme.staging.client_id", highlights: [[], [], []], kind: "uuid", secret: false, expired: false, preview: "00000000-0000-0000-0000-000000000000" },
  ];
  window.__emit = (event, payload) => {
    for (const [handler, name] of Object.entries(window.__listeners)) {
      if (name === event) callbacks[handler]({ event, payload, id: 0 });
    }
  };
  window.__listeners = {};
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "popup" }, currentWebview: { windowLabel: "popup", label: "popup" } },
    transformCallback: (cb) => { id += 1; callbacks[id] = cb; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      window.__calls.push(cmd === "set_view" ? `set_view:${args.view}` : cmd);
      switch (cmd) {
        case "status":
          return { state: "unlocked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J", notesHotkey: "Ctrl+Alt+N",
            hotkeyError: null, warnings: [], mode: "find", showKeyTips: false, quickUnlock: false };
        case "plugin:event|listen": window.__listeners[args.handler] = args.event; return args.handler;
        case "open_notes": return { folder: "C:\\fake\\notes", synced: false, note: null };
        case "search": return { items, close: [], filters: [] };
        case "start_value": return { text: "fake-password-123", source: "clipboard" };
        case "check_save": {
          const key = args.input.trim() || null;
          return { key, error: null, kind: "text", secret: true, expiry: null, expiryDate: null, aliases: [],
            existing: key === "acme.staging.url" ? { key, preview: "https://staging.example.com" } : null, suggestions: [] };
        }
        case "save_item":
          window.__saved.push({ input: args.args?.input ?? args.input, value: args.args?.value ?? args.value });
          return { key: (args.args?.input ?? args.input).trim(), clipboardNote: window.__saved.length === 1 ? "clipboard cleared" : null };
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
  for (const scheme of ["dark", "light"]) {
    const page = await browser.newPage({ viewport: { width: 640, height: 440 }, deviceScaleFactor: 2, colorScheme: scheme });
    await page.addInitScript(stub, scheme);
    page.on("pageerror", (e) => { if (!e.message.includes("unregisterListener")) { failed += 1; console.log("pageerror", e.message); } });
    await page.goto(process.argv[2]);
    const search = page.getByLabel("Search", { exact: true });
    await search.waitFor();
    await page.waitForTimeout(200);
    if (shots) await page.screenshot({ path: `${shots}/search-${scheme}.png` });
    if (scheme === "light") { await page.close(); continue; }

    const active = () => page.evaluate(() => document.activeElement?.getAttribute("aria-label"));
    const calls = () => page.evaluate(() => window.__calls);
    const legend = () => page.locator(".view:not([hidden]) .legend").innerText();

    check("search has focus on open", (await active()) === "Search");
    check("search legend: Copy, Paste, Reveal (secret selected), Keys",
      (await legend()).replace(/\s+/g, " ").trim() === "↵ Copy ⇧ ↵ Paste Ctrl R Reveal Ctrl / Shortcuts");
    await page.keyboard.press("ArrowDown");
    check("Reveal leaves the legend when a non-secret is selected", !(await legend()).includes("Reveal"));

    await search.fill("acme");
    await page.keyboard.press("Control+Tab");
    await page.getByLabel("Key to save the value under").waitFor();
    check("Ctrl+Tab opens Save with focus in the key field", (await active()) === "Key to save the value under");
    check("Save shows the clipboard value (masked as secret)", (await page.locator(".view:not([hidden]) .value-preview").innerText()).includes("•"));
    await page.keyboard.type("demo.local.password");
    await page.waitForTimeout(100);
    const readsOnFirstShow = (await calls()).filter((c) => c === "start_value").length;
    if (shots) await page.screenshot({ path: `${shots}/save-dark.png` });
    check("save legend: Save, Save and add another, Edit value, Shortcuts", (await legend()).replace(/\s+/g, " ").trim() === "↵ Save Ctrl ⇧ ↵ Save and add another Tab Edit value Ctrl / Shortcuts");

    await page.keyboard.press("Control+Shift+Tab");
    check("Ctrl+Shift+Tab back to Search keeps the query", (await search.inputValue()) === "acme" && (await active()) === "Search");
    await page.keyboard.press("Control+Tab");
    const key = page.getByLabel("Key to save the value under");
    check("Ctrl+Tab back to Save keeps the key", (await key.inputValue()) === "demo.local.password");
    check("Ctrl+Tab never opened the value editor", (await page.locator("textarea.value-editor").count()) === 0);
    check("switching back to Save does not read the clipboard again", (await calls()).filter((c) => c === "start_value").length === readsOnFirstShow);
    check("backend told each switch", JSON.stringify((await calls()).filter((c) => c.startsWith("set_view"))) ===
      JSON.stringify(["set_view:save", "set_view:find", "set_view:save"]));

    await key.fill("acme.staging.url");
    await page.waitForTimeout(100);
    check("existing key: legend shows Replace instead of Save", (await legend()).startsWith("Ctrl\n↵\nReplace") || (await legend()).replace(/\s+/g, " ").startsWith("Ctrl ↵ Replace"));
    await key.fill("demo.local.password");

    await page.keyboard.press("Control+/");
    await page.locator(".shortcut-list").waitFor();
    if (shots) await page.screenshot({ path: `${shots}/keys-dark.png` });
    check("Ctrl+/ shows the key sheet for Save", (await page.locator(".shortcut-group h2").first().innerText()).toUpperCase() === "SAVE");
    await page.keyboard.type("x");
    check("typing with the sheet open does not change the key", (await key.inputValue()) === "demo.local.password");
    await page.keyboard.press("Escape");
    check("Esc closes the sheet, not the popup", (await page.locator(".shortcut-list").count()) === 0 && !(await calls()).includes("hide"));
    check("focus returns to the key field", (await active()) === "Key to save the value under");

    await page.locator(".view:not([hidden]) .hint-button").click();
    check("clicking Ctrl+/ Keys opens the sheet", (await page.locator(".shortcut-list").count()) === 1);
    await page.keyboard.press("Control+/");
    check("Ctrl+/ again closes it", (await page.locator(".shortcut-list").count()) === 0);

    await page.evaluate(() => window.__emit("popup-shown", "find"));
    await page.waitForTimeout(100);
    check("Search hotkey while open switches and keeps the query", (await search.inputValue()) === "acme" && (await active()) === "Search");

    await page.getByRole("button", { name: "Save" }).click();
    check("clicking a view name switches", (await active()) === "Key to save the value under");

    await page.evaluate(() => window.__emit("popup-hidden", null));
    await page.evaluate(() => window.__emit("popup-shown", "find"));
    await search.waitFor();
    await page.waitForTimeout(100);
    check("reopening starts fresh", (await search.inputValue()) === "" && (await page.locator(".view").count()) === 1);

    // Save and add another.
    await page.getByRole("button", { name: "Save" }).click();
    await key.fill("acme.staging.client_id");
    await page.waitForTimeout(100);
    await page.keyboard.press("Control+Shift+Enter");
    await page.waitForTimeout(150);
    check("Ctrl+Shift+Enter saves the clipboard value", JSON.stringify(await page.evaluate(() => window.__saved)) ===
      JSON.stringify([{ input: "acme.staging.client_id", value: "fake-password-123" }]));
    check("popup stays open", !(await calls()).includes("hide"));
    check("key keeps its parent, focus in the key field", (await key.inputValue()) === "acme.staging." && (await active()) === "Key to save the value under");
    check("status says saved", (await page.locator(".view:not([hidden]) .status").innerText()).startsWith("Saved acme.staging.client_id · clipboard cleared"));
    check("value cleared, from clipboard gone", (await page.locator(".view:not([hidden]) .value-preview").innerText()).includes("next value") &&
      (await page.locator(".field-source").count()) === 0);
    if (shots) await page.screenshot({ path: `${shots}/add-another-dark.png` });
    await page.keyboard.type("client_secret");
    await page.keyboard.press("Control+Shift+Enter");
    await page.waitForTimeout(150);
    check("empty value refused", (await page.evaluate(() => window.__saved.length)) === 1 &&
      (await page.locator(".view:not([hidden]) .status").innerText()).includes("value is empty"));
    await page.keyboard.press("Tab");
    await page.keyboard.type("line-one");
    await page.keyboard.press("Shift+Enter");
    await page.keyboard.type("line-two");
    check("Shift+Enter is a new line in the value", (await page.locator("textarea.value-editor").inputValue()) === "line-one\nline-two");
    await page.keyboard.press("Control+Shift+Enter");
    await page.waitForTimeout(150);
    const saved = await page.evaluate(() => window.__saved);
    check("Ctrl+Shift+Enter from the value editor saves the typed value", saved.length === 2 &&
      saved[1].input === "acme.staging.client_secret" && saved[1].value === "line-one\nline-two");
    check("back in the key field with the parent", (await active()) === "Key to save the value under" && (await key.inputValue()) === "acme.staging.");
    await page.keyboard.press("Control+/");
    check("shortcut list has Save and add another", (await page.locator(".shortcut-list").innerText()).includes("Save and add another"));
    await page.keyboard.press("Escape");
    // The same press arriving twice must not also close the popup.
    await page.evaluate(() => window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", cancelable: true })));
    check("closing the list with Esc does not also close the popup", !(await calls()).includes("hide"));
    // A second press, not the one that just went back (see SAME_PRESS_MS in Popup).
    await page.waitForTimeout(350);
    await page.keyboard.press("Escape");
    check("Esc closes the popup", (await calls()).includes("hide"));
    await page.close();
  }
  await browser.close();
  process.exit(failed ? 1 : 0);
})();
