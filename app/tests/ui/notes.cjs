// Drives the Notes view in Chromium with the Tauri bridge stubbed. Fake text only.
const { chromium } = require("playwright");

const stub = (opts) => {
  window.__calls = [];
  window.__writes = [];
  const callbacks = {};
  let id = 0;
  let stamp = 1;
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
      window.__calls.push(cmd);
      switch (cmd) {
        case "status":
          return { state: "locked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J",
            notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: "notes", showKeyTips: false, quickUnlock: false };
        case "plugin:event|listen": window.__listeners[args.handler] = args.event; return args.handler;
        case "open_notes":
          return { folder: "C:\\fake\\notes", synced: opts.synced, note: opts.empty ? null : {
            name: "2026-12-08-143205.md", text: "# Deploy plan\nssh admin@203.0.113.7\n", format: { crlf: true, bom: false },
            stamp: { modifiedUs: 1, len: 10 }, readOnly: false, problem: null } };
        case "write_note": {
          window.__writes.push({ ...args });
          stamp += 1;
          const name = args.name ?? (args.text.trim() ? "2026-12-08-150000.md" : null);
          return { name, stamp: name ? { modifiedUs: stamp, len: args.text.length } : null,
            keptOther: args.text.includes("conflict") ? "2026-12-08-143205 (changed elsewhere).md" : null };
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
  for (const scheme of ["dark", "light"]) {
    const page = await browser.newPage({ viewport: { width: 640, height: 440 }, deviceScaleFactor: 2, colorScheme: scheme });
    await page.addInitScript(stub, { synced: false, empty: false });
    page.on("pageerror", (e) => { if (!e.message.includes("unregisterListener")) { failed += 1; console.log("pageerror", e.message); } });
    await page.goto(process.argv[2]);
    const editor = page.getByLabel("Note", { exact: true });
    await editor.waitFor();
    await page.waitForTimeout(200);
    if (shots) await page.screenshot({ path: `${shots}/notes-${scheme}.png` });
    if (scheme === "light") { await page.close(); continue; }

    const active = () => page.evaluate(() => document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.tagName);
    const writes = () => page.evaluate(() => window.__writes);
    const legend = () => page.locator(".view:not([hidden]) .legend").innerText();

    check("opens on Notes while the vault is locked, no unlock form", (await page.locator(".unlock-view").count()) === 0);
    check("editor has focus", (await active()) === "Note");
    check("cursor at the end", await cursorAtEnd(editor));
    check("title from the first line", (await page.locator(".note-title").innerText()) === "Deploy plan");
    check("says not encrypted", (await page.locator(".notes-view .badge").innerText()) === "Not encrypted");
    check("legend: New note, All notes, Shortcuts", (await legend()).replace(/\s+/g, " ").trim() === "Ctrl N New note Ctrl L All notes Ctrl D Open in window Ctrl / Shortcuts");

    await page.keyboard.type("echo fake");
    check("no save while typing", (await writes()).length === 0);
    await page.waitForTimeout(700);
    let w = await writes();
    check("saves half a second after typing stops", w.length === 1 && w[0].name === "2026-12-08-143205.md" &&
      w[0].text.endsWith("203.0.113.7\necho fake") && w[0].format.crlf === true && w[0].stamp.modifiedUs === 1);
    check("shows Saved", (await page.locator(".note-mark").innerText()).trim() === "Saved");

    await page.keyboard.type(" more");
    await page.waitForTimeout(700);
    w = await writes();
    check("next save sends the stamp of the previous one", w.length === 2 && w[1].stamp.modifiedUs === 2);

    await page.keyboard.press("Tab");
    check("Tab types a tab character", (await noteText(editor)).endsWith("more\t") && (await active()) === "Note");

    await page.keyboard.press("Control+Tab");
    await page.waitForTimeout(100);
    check("Ctrl+Tab to Search shows the unlock form with focus", (await page.locator(".view:not([hidden]) .unlock-view").count()) === 1 &&
      (await page.evaluate(() => document.activeElement?.type)) === "password");
    w = await writes();
    check("switching away saves at once", w.length === 3 && w[2].text.endsWith("more\t"));
    await page.keyboard.press("Control+/");
    check("shortcut list works while locked", (await page.locator(".shortcut-list").count()) === 1 &&
      (await page.locator(".shortcut-list").innerText()).includes("Open Notes"));
    await page.keyboard.press("Escape");
    await page.keyboard.press("Control+Shift+Tab");
    check("back to Notes keeps the text and the cursor", (await noteText(editor)).endsWith("more\t") && (await active()) === "Note");

    await page.keyboard.press("Control+n");
    check("Ctrl+N starts an empty new note", (await noteText(editor)) === "" && (await page.locator(".note-title").innerText()) === "New note");
    await page.keyboard.press("Control+z");
    check("Ctrl+Z in a new note does not bring back the other note", (await noteText(editor)) === "");
    await page.keyboard.press("Tab");
    await page.keyboard.type("x");
    await page.keyboard.press("Enter");
    await page.keyboard.type("y");
    check("Enter is a plain line break, without the line's indentation", (await noteText(editor)) === "\tx\ny");
    for (let i = 0; i < 4; i += 1) await page.keyboard.press("Control+z");
    check("Ctrl+Z undoes the typing", (await noteText(editor)) === "");
    await page.keyboard.type("scratch list");
    await page.waitForTimeout(700);
    await page.keyboard.type(" two");
    await page.waitForTimeout(700);
    w = await writes();
    check("a new note is created once, then saved under its name",
      w.length === 5 && w[3].name === null && w[3].stamp === null && w[4].name === "2026-12-08-150000.md" && w[4].format.crlf === false);

    await page.keyboard.type(" conflict");
    await page.waitForTimeout(700);
    check("a change made elsewhere is reported", (await page.locator(".notes-view .status").innerText()).includes("(changed elsewhere)"));

    await page.keyboard.type(" last words");
    await page.waitForTimeout(350);
    await page.keyboard.press("Escape");
    check("Esc closes the popup", (await page.evaluate(() => window.__calls)).includes("hide"));
    await page.evaluate(() => window.__emit("popup-hidden", null));
    await page.waitForTimeout(100);
    w = await writes();
    check("closing saves what was typed", w[w.length - 1].text.endsWith("last words"));
    await page.close();
  }

  // No notes yet, folder in OneDrive.
  const page = await browser.newPage({ viewport: { width: 640, height: 440 }, deviceScaleFactor: 2, colorScheme: "dark" });
  await page.addInitScript(stub, { synced: true, empty: true });
  await page.goto(process.argv[2]);
  await page.getByLabel("Note", { exact: true }).waitFor();
  await page.waitForTimeout(150);
  check("no notes: a blank new note", (await page.locator(".note-title").innerText()) === "New note");
  check("OneDrive is named", (await page.locator(".notes-view .badge").innerText()).includes("OneDrive"));
  if (shots) await page.screenshot({ path: `${shots}/notes-empty-dark.png` });
  await page.keyboard.press("Escape");
  await page.evaluate(() => window.__emit("popup-hidden", null));
  await page.waitForTimeout(100);
  check("an untouched blank note is never written", (await page.evaluate(() => window.__writes.length)) === 0);
  await browser.close();
  process.exit(failed ? 1 : 0);
})();
