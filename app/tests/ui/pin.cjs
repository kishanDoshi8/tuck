// Pinning notes: the popup's Ctrl+P and list marks, and a note window
// (label note-1), with the Tauri bridge stubbed. Fake text and values only.
const { chromium } = require("playwright");

const stub = (label) => {
  window.__calls = [];
  window.__args = [];
  window.__writes = [];
  window.__items = {};
  window.__locked = true;
  window.__pinned = ["b.md"];
  const now = Date.now();
  const files = {
    "a.md": { text: "Deploy plan\nrestart nginx", modified: now - 60_000 },
    "b.md": { text: "Hosts\nnginx on 203.0.113.7", modified: now - 3_600_000 },
    "c.md": { text: "Shopping\nmilk", modified: now - 86_400_000 },
  };
  const title = (t) => (t.split("\n").map((l) => l.trim()).find((l) => l) ?? "").replace(/^#+/, "").trim();
  const callbacks = {};
  let id = 0;
  window.__listeners = {};
  window.__fire = (event, payload) => {
    for (const [handler, name] of Object.entries(window.__listeners)) {
      if (name === event) callbacks[handler]?.({ event, id: 1, payload });
    }
  };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label }, currentWebview: { windowLabel: label, label } },
    transformCallback: (cb) => { id += 1; callbacks[id] = cb; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      window.__calls.push(cmd);
      window.__args.push([cmd, args]);
      const locked = () => { throw { code: "locked", message: "The vault is locked" }; };
      const content = (name) => ({ name, text: files[name].text, format: { crlf: false, bom: false },
        stamp: { modifiedUs: files[name].modified * 1000, len: 1 }, readOnly: false, problem: null });
      switch (cmd) {
        case "status":
          return { state: window.__locked ? "locked" : "unlocked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K",
            saveHotkey: "Ctrl+Alt+J", notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: "notes",
            showKeyTips: false, quickUnlock: false };
        case "plugin:event|listen": window.__listeners[args.handler] = args.event; return args.handler;
        case "open_notes": return { folder: "C:\\fake\\notes", synced: false, note: content("a.md") };
        case "open_pinned_note": return { folder: "C:\\fake\\notes", synced: false, note: content("b.md") };
        case "read_note": return content(args.name);
        case "write_note": {
          const name = args.name ?? "new.md";
          files[name] = { text: args.text, modified: Date.now() };
          window.__writes.push(args.text);
          return { name, stamp: { modifiedUs: Date.now() * 1000, len: 1 }, keptOther: null };
        }
        case "pin_note": return null;
        case "list_notes":
          return Object.entries(files)
            .map(([name, f]) => ({ name, title: title(f.text), snippet: f.text.split("\n")[1] ?? "", modifiedMs: f.modified,
              pinned: window.__pinned.includes(name) }))
            .sort((x, y) => y.modifiedMs - x.modifiedMs);
        case "delete_note": delete files[args.name]; return args.name;
        case "check_paste": return args.text.includes("PASSWORD=") ? { value: args.text.trim(), kind: "env" } : null;
        case "check_save":
          if (window.__locked) locked();
          return { key: args.input.trim() || null, error: null, kind: "env", secret: true, expiry: null, expiryDate: null, aliases: [],
            existing: null, suggestions: [] };
        case "save_item":
          if (window.__locked) locked();
          window.__items[args.input.trim()] = args.value;
          return { key: args.input.trim(), clipboardNote: null };
        case "unlock": window.__locked = false; return null;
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

async function open(browser, label, size) {
  const context = await browser.newContext({ viewport: size, deviceScaleFactor: 2, colorScheme: "dark",
    permissions: ["clipboard-read", "clipboard-write"] });
  const page = await context.newPage();
  await page.addInitScript(stub, label);
  page.on("pageerror", (e) => { if (!e.message.includes("unregisterListener")) { failed += 1; console.log("pageerror", e.message); } });
  await page.goto(process.argv[2]);
  await page.getByLabel("Note", { exact: true }).waitFor();
  await page.waitForTimeout(150);
  return page;
}

const tidy = (t) => t.replace(/\s+/g, " ").trim();

(async () => {
  const browser = await chromium.launch();

  // --- The popup ---
  let page = await open(browser, "popup", { width: 640, height: 440 });
  let editor = page.getByLabel("Note", { exact: true });
  const legend = () => page.locator(".view:not([hidden]) .legend").innerText().then(tidy);
  const state = () => page.locator(".note-mark").innerText().then(tidy);
  const args = (cmd) => page.evaluate((c) => window.__args.filter(([n]) => n === c).map(([, a]) => a), cmd);

  check("a saved note shows the note icon, no colour, no extra icon", (await state()) === "Saved" &&
    (await page.locator(".note-mark svg").count()) === 1 && // The note icon, the formatting button and the pin button.
    (await page.locator(".note-bar svg").count()) === 3);
  check("the header has a pin button", (await page.getByRole("button", { name: "Pin the note" }).count()) === 1);
  check("legend has Ctrl P Pin", (await legend()) === "Ctrl N New note Ctrl L All notes Ctrl P Pin Ctrl / Shortcuts");
  await editor.press("End");
  await page.keyboard.type(" now");
  check("typing turns the note icon into the quiet ring", (await state()) === "Saving…" &&
    (await page.locator(".note-mark .spinner-quiet").count()) === 1 && (await page.locator(".note-mark svg").count()) === 0);
  if (shots) await page.screenshot({ path: `${shots}/pin-editing-dark.png` });
  await page.waitForTimeout(700);
  check("then the note icon again", (await state()) === "Saved" && (await page.locator(".note-mark svg").count()) === 1);

  await page.keyboard.type(" more");
  await page.keyboard.press("Control+P");
  await page.waitForTimeout(150);
  const pins = await args("pin_note");
  check("Ctrl+P saves first, then pins a.md", pins.length === 1 && pins[0].name === "a.md" &&
    (await page.evaluate(() => window.__writes.at(-1))).endsWith("now more"));
  check("the popup's editor moves on to a new note", (await noteText(editor)) === "" &&
    (await page.locator(".note-title").innerText()) === "New note");

  // The list: b.md is pinned.
  await page.keyboard.press("Control+L");
  await page.waitForTimeout(150);
  const badges = await page.locator(".note-list li .note-row-pin").count();
  check("a pinned note is marked in the list", badges === 1 &&
    (await page.locator(".note-list li", { hasText: "Hosts" }).locator(".note-row-pin").count()) === 1);
  await page.keyboard.press("ArrowDown");
  check("legend on a pinned note: go to its window, no delete", (await legend()) === "↵ Go to its window Esc Back to the note Ctrl / Shortcuts");
  if (shots) await page.screenshot({ path: `${shots}/pin-list-dark.png` });
  await page.keyboard.press("Delete");
  await page.waitForTimeout(50);
  check("Del on a pinned note is refused", (await page.locator(".status-error").innerText()).includes("is pinned. Close its window first") &&
    !(await page.evaluate(() => window.__calls)).includes("delete_note"));
  await page.keyboard.press("Enter");
  await page.waitForTimeout(100);
  check("Enter on a pinned note goes to its window", (await args("pin_note")).at(-1).name === "b.md" &&
    !(await page.evaluate(() => window.__calls)).includes("read_note"));
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Control+P");
  await page.waitForTimeout(100);
  check("Ctrl+P in the list pins the selected note", (await args("pin_note")).at(-1).name === "c.md");
  await page.evaluate(() => { window.__pinned = ["b.md", "c.md"]; window.__fire("notes-pins-changed", null); });
  await page.waitForTimeout(150);
  check("pins-changed updates the marks", (await page.locator(".note-list li .note-row-pin").count()) === 2);
  await page.context().close();

  // --- A note window ---
  page = await open(browser, "note-1", { width: 520, height: 600 });
  editor = page.getByLabel("Note", { exact: true });
  check("the window opens its pinned note", (await noteText(editor)).startsWith("Hosts"));
  check("the window title is the note's", (await args("plugin:window|set_title")).some((a) => a.value === "Hosts – tuck"));
  check("the header has an unpin button", (await page.getByRole("button", { name: "Unpin the note" }).count()) === 1);
  check("window legend: Ctrl P Unpin and close, no shortcut list", (await legend()) === "Ctrl P Unpin and close");
  check("no view strip in the window", (await page.locator(".view-strip").count()) === 0);
  await page.keyboard.press("Control+L");
  await page.keyboard.press("Control+N");
  await page.waitForTimeout(100);
  check("Ctrl+L and Ctrl+N do nothing here", (await page.locator(".note-list").count()) === 0 && (await noteText(editor)).startsWith("Hosts"));
  await page.keyboard.press("Tab");
  check("Tab still indents", (await noteText(editor)).includes("\t"));
  if (shots) await page.screenshot({ path: `${shots}/pin-window-dark.png` });

  await page.keyboard.type("x");
  await page.evaluate(() => window.dispatchEvent(new Event("blur")));
  await page.waitForTimeout(100);
  check("leaving the window saves at once, and does not unpin", (await page.evaluate(() => window.__writes.at(-1) ?? "")).endsWith("\tx") &&
    !(await page.evaluate(() => window.__calls)).includes("unpin_note"));

  // A secret pasted while locked: the unlock form shows here, then it moves.
  await page.keyboard.press("Enter");
  await page.evaluate((t) => navigator.clipboard.writeText(t), "DB_PASSWORD=fake-password-123");
  await page.keyboard.press("Control+V");
  await page.waitForTimeout(150);
  check("the nudge works in the window", (await page.locator(".nudge").count()) === 1);
  await page.context().close();

  page = await open(browser, "note-1", { width: 520, height: 600 });
  editor = page.getByLabel("Note", { exact: true });
  await editor.press("End");
  await page.evaluate((t) => navigator.clipboard.writeText(t), "\nDB_PASSWORD=fake-password-123");
  await page.keyboard.press("Control+V");
  await page.waitForTimeout(150);
  await page.keyboard.press("Control+Enter");
  await page.waitForTimeout(50);
  await page.keyboard.type("acme.local.db_password");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(150);
  check("locked: the unlock form shows in the window", (await page.locator(".view:not([hidden]) .unlock-view").count()) === 1);
  if (shots) await page.screenshot({ path: `${shots}/pin-window-unlock-dark.png` });
  await page.keyboard.press("Escape");
  await page.waitForTimeout(50);
  check("Esc goes back to the note, nudge kept", (await page.locator(".view:not([hidden]) .unlock-view").count()) === 0 &&
    (await page.locator(".nudge").count()) === 1);
  // The key field kept what was typed.
  await page.keyboard.press("Control+Enter");
  await page.waitForTimeout(50);
  await page.keyboard.press("Enter");
  await page.waitForTimeout(150);
  await page.keyboard.type("fake-password-123");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(400);
  check("after unlocking, the secret moved and the note points to it",
    (await page.evaluate(() => window.__items["acme.local.db_password"])) === "DB_PASSWORD=fake-password-123" &&
    (await noteText(editor)).includes("[[acme.local.db_password]]"));

  // Closing: the X saves first, then the window is destroyed.
  await page.keyboard.type(" last words");
  await page.evaluate(() => window.__fire("tauri://close-requested", null));
  await page.waitForTimeout(200);
  const calls = await page.evaluate(() => window.__calls);
  check("closing saves, then destroys the window", (await page.evaluate(() => window.__writes.at(-1))).endsWith("last words") &&
    calls.lastIndexOf("unpin_note") > calls.lastIndexOf("write_note") &&
    calls.lastIndexOf("plugin:window|destroy") > calls.lastIndexOf("unpin_note"));
  await page.context().close();

  page = await open(browser, "note-1", { width: 520, height: 600 });
  editor = page.getByLabel("Note", { exact: true });
  await editor.press("End");
  await page.keyboard.type(" bye");
  await page.keyboard.press("Control+P");
  await page.waitForTimeout(150);
  const unpinCalls = await page.evaluate(() => window.__calls);
  check("Ctrl+P in the window saves and closes it", (await page.evaluate(() => window.__writes.at(-1))).endsWith(" bye") &&
    unpinCalls.lastIndexOf("unpin_note") > unpinCalls.lastIndexOf("write_note") &&
    unpinCalls.lastIndexOf("plugin:window|destroy") > unpinCalls.lastIndexOf("unpin_note"));


  await browser.close();
  process.exit(failed ? 1 : 0);
})();
