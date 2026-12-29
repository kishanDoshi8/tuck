// The notes list (Ctrl+L) in Chromium with the Tauri bridge stubbed: a fake
// notes folder in memory. Fake text only.
const { chromium } = require("playwright");

const stub = () => {
  window.__calls = [];
  const now = Date.now();
  const files = {
    "a.md": { text: "Deploy plan\nrestart nginx", modified: now - 60_000 },
    "b.md": { text: "Hosts\nnginx on 203.0.113.7", modified: now - 3_600_000 },
    "c.md": { text: "Shopping\nmilk", modified: now - 86_400_000 },
  };
  const title = (t) => (t.split("\n").map((l) => l.trim()).find((l) => l) ?? "").replace(/^#+/, "").trim();
  window.__files = files;
  const callbacks = {};
  let id = 0;
  window.__listeners = {};
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "popup" }, currentWebview: { windowLabel: "popup", label: "popup" } },
    transformCallback: (cb) => { id += 1; callbacks[id] = cb; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      window.__calls.push(cmd);
      const content = (name) => ({ name, text: files[name].text, format: { crlf: false, bom: false },
        stamp: { modifiedUs: files[name].modified * 1000, len: 1 }, readOnly: false, problem: null });
      switch (cmd) {
        case "status":
          return { state: "unlocked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J",
            notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: "notes", showKeyTips: false, quickUnlock: false };
        case "plugin:event|listen": window.__listeners[args.handler] = args.event; return args.handler;
        case "open_notes": return { folder: "C:\\fake\\notes", synced: false, note: content("a.md") };
        case "read_note": return content(args.name);
        case "write_note": {
          const name = args.name ?? "new.md";
          files[name] = { text: args.text, modified: Date.now() };
          return { name, stamp: { modifiedUs: Date.now() * 1000, len: 1 }, keptOther: null };
        }
        case "list_notes": {
          const words = args.filter.toLowerCase().split(/\s+/).filter(Boolean);
          const rows = [];
          for (const [name, f] of Object.entries(files)) {
            const t = title(f.text).toLowerCase();
            const body = f.text.toLowerCase();
            if (!words.every((w) => t.includes(w) || body.includes(w))) continue;
            const inTitle = words.every((w) => t.includes(w));
            rows.push({ rank: inTitle ? 0 : 1, name, title: title(f.text), snippet: f.text.split("\n")[1] ?? "", modifiedMs: f.modified });
          }
          rows.sort((x, y) => x.rank - y.rank || y.modifiedMs - x.modifiedMs);
          return rows;
        }
        case "delete_note": delete files[args.name]; return args.name;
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
  const page = await browser.newPage({ viewport: { width: 640, height: 440 }, deviceScaleFactor: 2, colorScheme: "dark" });
  await page.addInitScript(stub);
  page.on("pageerror", (e) => { if (!e.message.includes("unregisterListener")) { failed += 1; console.log("pageerror", e.message); } });
  await page.goto(process.argv[2]);
  const editor = page.getByLabel("Note", { exact: true });
  await editor.waitFor();
  await page.waitForTimeout(150);
  const legend = () => page.locator(".view:not([hidden]) .legend").innerText().then((t) => t.replace(/\s+/g, " ").trim());
  const rows = () => page.locator(".note-list li .note-row-title").allInnerTexts();
  const active = () => page.evaluate(() => document.activeElement?.getAttribute("aria-label"));

  check("editor legend: New note, All notes, Shortcuts", (await legend()) === "Ctrl N New note Ctrl L All notes Ctrl D Open in window Ctrl / Shortcuts");
  await page.keyboard.type(" now");
  await page.keyboard.press("Control+l");
  await page.locator(".note-list").waitFor();
  await page.waitForTimeout(100);
  check("Ctrl+L saved the note first", (await page.evaluate(() => window.__files["a.md"].text)).endsWith("nginx now"));
  check("list: newest first, focus in the filter", JSON.stringify(await rows()) === JSON.stringify(["Deploy plan", "Hosts", "Shopping"]) &&
    (await active()) === "Filter notes");
  check("the open note is marked", (await page.locator(".note-list li[data-index]").first().innerText()).includes("open"));
  check("list legend: Open, Delete, Back", (await legend()) === "↵ Open Del Delete Esc Back to the note Ctrl / Shortcuts");
  if (shots) await page.screenshot({ path: `${shots}/notes-list-dark.png` });

  await page.keyboard.type("nginx");
  await page.waitForTimeout(100);
  check("filter: every word, title or text", JSON.stringify(await rows()) === JSON.stringify(["Deploy plan", "Hosts"]));
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(100);
  check("Enter opens the selected note in the editor, cursor at the end",
    (await noteText(editor)) === "Hosts\nnginx on 203.0.113.7" && (await active()) === "Note" &&
    (await cursorAtEnd(editor)));

  await page.keyboard.press("Control+l");
  await page.locator(".note-list").waitFor();
  await page.waitForTimeout(100);
  await page.keyboard.press("Escape");
  check("Esc in the list goes back to the note, popup stays open", (await active()) === "Note" && !(await page.evaluate(() => window.__calls)).includes("hide"));

  await page.keyboard.press("Control+l");
  await page.locator(".note-list").waitFor();
  await page.waitForTimeout(100);
  await page.keyboard.press("ArrowDown"); // Hosts is newest now? find it by title instead
  const titles = await rows();
  const hostsIndex = titles.indexOf("Hosts");
  for (let i = 1; i < hostsIndex; i++) await page.keyboard.press("ArrowDown");
  if (hostsIndex === 0) await page.keyboard.press("ArrowUp");
  await page.keyboard.press("Delete");
  check("Delete asks first", (await page.locator(".notes-view .status").innerText()).includes("Delete “Hosts”?") &&
    (await legend()) === "↵ Delete Esc Keep Ctrl / Shortcuts");
  if (shots) await page.screenshot({ path: `${shots}/notes-delete-dark.png` });
  await page.keyboard.press("Escape");
  check("Esc keeps it, list stays", (await rows()).includes("Hosts") && (await page.locator(".note-list").count()) === 1);
  await page.keyboard.press("Delete");
  await page.keyboard.press("Enter");
  await page.waitForTimeout(100);
  check("Enter deletes it", !(await rows()).includes("Hosts") && !(await page.evaluate(() => "b.md" in window.__files)));
  await page.keyboard.press("Escape");
  check("deleting the open note leaves a new blank note", (await noteText(editor)) === "" &&
    (await page.locator(".note-title").innerText()) === "New note");

  await page.keyboard.press("Control+l");
  await page.locator(".note-list").waitFor();
  await page.keyboard.type("zzz");
  await page.waitForTimeout(100);
  check("no match says so", (await page.locator(".note-list li.empty").innerText()) === "No notes match.");
  await page.keyboard.press("Control+n");
  check("Ctrl+N from the list starts a new note", (await active()) === "Note");
  // A second press, not the one that just went back (see SAME_PRESS_MS in Popup).
  await page.waitForTimeout(350);
  await page.keyboard.press("Escape");
  check("Esc in the editor closes the popup", (await page.evaluate(() => window.__calls)).includes("hide"));
  await browser.close();
  process.exit(failed ? 1 : 0);
})();
