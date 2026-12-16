// The secrets nudge in Notes, with the Tauri bridge stubbed. Fake values only.
const { chromium } = require("playwright");

const stub = () => {
  window.__calls = [];
  window.__writes = [];
  window.__items = {};
  window.__locked = true;
  const callbacks = {};
  let id = 0;
  window.__listeners = {};
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "popup" }, currentWebview: { windowLabel: "popup", label: "popup" } },
    transformCallback: (cb) => { id += 1; callbacks[id] = cb; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      window.__calls.push(cmd);
      const locked = () => { throw { code: "locked", message: "The vault is locked" }; };
      switch (cmd) {
        case "status":
          return { state: window.__locked ? "locked" : "unlocked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K",
            saveHotkey: "Ctrl+Alt+J", notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: "notes",
            showKeyTips: false, quickUnlock: false };
        case "plugin:event|listen": window.__listeners[args.handler] = args.event; return args.handler;
        case "open_notes": return { folder: "C:\\fake\\notes", synced: false, note: { name: "n.md", text: "Steps\n",
          format: { crlf: false, bom: false }, stamp: { modifiedUs: 1, len: 1 }, readOnly: false, problem: null } };
        case "write_note": window.__writes.push(args.text); return { name: "n.md", stamp: { modifiedUs: 2, len: 1 }, keptOther: null };
        case "check_paste": return args.text.includes("PASSWORD=") ? { value: args.text.trim(), kind: "env" } : null;
        case "check_save":
          if (window.__locked) locked();
          return { key: args.input.trim() || null, error: args.input.trim() ? null : "Type a key", kind: "env", secret: true,
            expiry: null, expiryDate: null, aliases: [], existing: args.input.trim() in window.__items ? { key: args.input.trim(), preview: null } : null, suggestions: [] };
        case "save_item":
          if (window.__locked) locked();
          window.__items[args.input.trim()] = args.value;
          return { key: args.input.trim(), clipboardNote: null };
        case "unlock": window.__locked = false; return null;
        case "search": return { items: [], close: [], filters: [] };
        default: return null;
      }
    },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
};

const shots = process.argv[3];
let failed = 0;
const check = (name, ok) => { if (!ok) failed += 1; console.log(`${ok ? "PASS" : "FAIL"}  ${name}`); };
// The note's text and caret, read from the CodeMirror editor's lines.
const noteText = (editor) => editor.page().evaluate(() => [...document.querySelectorAll(".cm-content .cm-line")]
  .map((line) => {
    if (line.querySelector(".cm-placeholder")) return "";
    // A chip shows its key; the text behind it is [[key]].
    const copy = line.cloneNode(true);
    copy.querySelectorAll(".key-chip").forEach((chip) => { chip.textContent = `[[${chip.textContent}]]`; });
    return copy.textContent;
  }).join("\n"));
const cursorAtEnd = (editor) => editor.page().evaluate(() => {
  const content = document.querySelector(".cm-content");
  const selection = getSelection();
  const before = document.createRange();
  before.setStart(content, 0);
  before.setEnd(selection.focusNode, selection.focusOffset);
  return selection.isCollapsed && before.toString().length === content.textContent.length;
});

(async () => {
  const browser = await chromium.launch();
  const context = await browser.newContext({ viewport: { width: 640, height: 440 }, deviceScaleFactor: 2, colorScheme: "dark",
    permissions: ["clipboard-read", "clipboard-write"] });
  const page = await context.newPage();
  await page.addInitScript(stub);
  page.on("pageerror", (e) => { if (!e.message.includes("unregisterListener")) { failed += 1; console.log("pageerror", e.message); } });
  await page.goto(process.argv[2]);
  const editor = page.getByLabel("Note", { exact: true });
  await editor.waitFor();
  await page.waitForTimeout(150);
  const paste = async (text) => {
    await page.evaluate((t) => navigator.clipboard.writeText(t), text);
    await page.keyboard.press("Control+V");
    await page.waitForTimeout(100);
  };
  const legend = () => page.locator(".view:not([hidden]) .legend").innerText().then((t) => t.replace(/\s+/g, " ").trim());
  const writes = () => page.evaluate(() => window.__writes);

  await paste("ssh admin@203.0.113.7");
  await page.waitForTimeout(700);
  check("an ordinary paste shows no nudge and saves", (await page.locator(".nudge").count()) === 0 && (await writes()).length === 1);

  await page.keyboard.press("Enter");
  await paste("DB_PASSWORD=fake-password-123");
  check("a secret paste shows the nudge", (await page.locator(".nudge").innerText()).includes("looks like a secret"));
  check("nudge legend", (await legend()) === "Ctrl ↵ Move to the vault Esc Keep in the note Ctrl / Shortcuts");
  await page.waitForTimeout(800);
  check("the note is not saved while the nudge shows", !(await writes()).some((t) => t.includes("fake-password")));
  if (shots) await page.screenshot({ path: `${shots}/nudge-dark.png` });

  // A click on the message must not take focus from the note, or Esc closes the popup.
  await page.locator(".nudge").click();
  check("clicking the nudge keeps focus in the note", (await page.evaluate(() => document.activeElement?.getAttribute("aria-label"))) === "Note");
  await page.keyboard.press("Escape");
  await page.waitForTimeout(100);
  check("Esc keeps it in the note, saves, popup stays open", (await page.locator(".nudge").count()) === 0 &&
    (await writes()).some((t) => t.includes("fake-password")) && !(await page.evaluate(() => window.__calls)).includes("hide"));

  await page.keyboard.press("Enter");
  await paste("API_PASSWORD=fake-password-456");
  await page.keyboard.press("Control+Enter");
  await page.waitForTimeout(50);
  check("Ctrl+Enter asks for a key", (await page.evaluate(() => document.activeElement?.getAttribute("aria-label"))) === "Key to save the secret under");
  await page.keyboard.type("acme.local.api_password");
  if (shots) await page.screenshot({ path: `${shots}/nudge-key-dark.png` });
  await page.keyboard.press("Enter");
  await page.waitForTimeout(150);
  check("locked: the unlock form shows", (await page.locator(".view:not([hidden]) .unlock-view").count()) === 1);
  await page.keyboard.type("fake-password-123");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(400);
  const text = await noteText(editor);
  check("after unlocking, back in Notes and the secret moved", (await page.locator(".view-tab.active").innerText()) === "Notes" &&
    (await page.evaluate(() => window.__items["acme.local.api_password"])) === "API_PASSWORD=fake-password-456");
  check("the note now points to the key", text.includes("[[acme.local.api_password]]") && !text.includes("fake-password-456"));
  await page.waitForTimeout(700);
  check("the secret never reached the file", !(await writes()).some((t) => t.includes("fake-password-456")) &&
    (await writes()).some((t) => t.includes("[[acme.local.api_password]]")));
  check("status says where it went", (await page.locator(".notes-view .status").innerText()).includes("Moved to the vault as acme.local.api_password"));

  await page.keyboard.press("Enter");
  await paste("X_PASSWORD=fake-password-789");
  await page.locator(".nudge").waitFor();
  await page.keyboard.press("Control+Enter");
  // The key field takes focus on the next tick.
  await page.waitForTimeout(50);
  await page.keyboard.type("acme.local.api_password");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(150);
  check("an existing key is refused", (await page.locator(".nudge").innerText()).includes("already exists. Ctrl+Enter replaces it."));
  await page.keyboard.press("Escape");
  check("Esc in the key field goes back to the note, nudge stays", (await page.locator(".nudge").count()) === 1 &&
    (await page.evaluate(() => document.activeElement?.getAttribute("aria-label"))) === "Note");
  await page.keyboard.press("Escape");
  check("Esc keeps the secret in the note", (await page.locator(".nudge").count()) === 0);
  // The same press arriving twice, and Esc held down, must not also close.
  await page.evaluate(() => window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", cancelable: true })));
  await page.keyboard.down("Escape");
  await page.keyboard.down("Escape");
  await page.keyboard.up("Escape");
  check("going back with Esc does not also close the popup", !(await page.evaluate(() => window.__calls)).includes("hide"));
  // A second press, not the one that just went back (see SAME_PRESS_MS in Popup).
  await page.waitForTimeout(350);
  await page.keyboard.press("Escape");
  check("then Esc closes the popup", (await page.evaluate(() => window.__calls)).includes("hide"));
  await browser.close();
  process.exit(failed ? 1 : 0);
})();
