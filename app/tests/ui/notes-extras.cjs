// Notes: strikethrough and highlight, the header's edited time and word
// count, the notes list grouped by day, and tables, with the Tauri bridge
// stubbed. Fake values only.
const { chromium } = require("playwright");

const stub = () => {
  const now = Date.now();
  const midnight = new Date(now);
  midnight.setHours(0, 0, 0, 0);
  const day = 24 * 3600_000;
  // One note per group: today, yesterday, 3 days ago, 40 days ago.
  window.__notes = [
    { name: "a.md", title: "Today note", snippet: "a", modifiedMs: now - 60_000, inWindow: false },
    { name: "b.md", title: "Yesterday note", snippet: "b", modifiedMs: midnight.getTime() - day / 2, inWindow: false },
    { name: "c.md", title: "Week note", snippet: "c", modifiedMs: midnight.getTime() - 3 * day, inWindow: false },
    { name: "d.md", title: "Old note", snippet: "d", modifiedMs: now - 40 * day, inWindow: false },
  ];
  let id = 0;
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "popup" }, currentWebview: { windowLabel: "popup", label: "popup" } },
    transformCallback: () => { id += 1; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      switch (cmd) {
        case "status":
          return { state: "unlocked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J",
            notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: "notes", showKeyTips: false,
            notesFormatting: true, quickUnlock: false };
        case "plugin:event|listen": return args.handler;
        case "open_notes":
          // An existing note, last written 5 minutes ago.
          return { folder: "C:\\fake\\notes", synced: false,
            note: { name: "a.md", text: "# Plan\n- [ ] one two\n[[acme.prod.host]] three", format: { crlf: false, bom: false },
              stamp: { modifiedUs: (now - 5 * 60_000) * 1000, len: 10 }, readOnly: false, problem: null } };
        case "write_note": return { name: "a.md", stamp: { modifiedUs: Date.now() * 1000, len: 1 }, keptOther: null };
        case "check_paste": return null;
        case "list_notes":
          return args.filter ? window.__notes.filter((n) => n.title.toLowerCase().includes(args.filter.toLowerCase())) : window.__notes;
        default: return null;
      }
    },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
};

let failed = 0;
const check = (name, ok) => { if (!ok) failed += 1; console.log(`${ok ? "PASS" : "FAIL"}  ${name}`); };
const view = (page, fn, arg) => page.evaluate(([body, a]) => {
  const v = document.querySelector(".cm-content").cmTile.root.view;
  return new Function("view", "arg", body)(v, a);
}, [fn, arg]);
const docText = (page) => view(page, "return view.state.doc.toString()");
const setDoc = (page, text, cursor = text.length) =>
  view(page, "view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: arg[0] }, selection: { anchor: arg[1] } })", [text, cursor]);
const setCursor = (page, anchor, head = anchor) => view(page, "view.dispatch({ selection: { anchor: arg[0], head: arg[1] } })", [anchor, head]);

(async () => {
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 640, height: 600 }, colorScheme: "dark" });
  await page.addInitScript(stub);
  page.on("pageerror", (e) => { if (!e.message.includes("unregisterListener")) { failed += 1; console.log("pageerror", e.message); } });
  await page.goto(process.argv[2]);
  await page.getByLabel("Note", { exact: true }).waitFor();
  await page.waitForTimeout(300);
  const key = (k) => page.keyboard.press(k);

  // Header: edited time and words.
  const details = () => page.locator(".note-details").innerText();
  check("the header says when the note was edited and its words (a chip is one word, marks none)",
    (await details()) === "Edited 5 minutes ago · 5 words");
  await page.keyboard.type(" four");
  check("typing: edited just now, and the count follows", (await details()) === "Edited just now · 6 words");
  await key("Control+n");
  await page.waitForTimeout(100);
  check("a blank new note says it saves as you type", (await details()) === "Saves as you type");

  // Strikethrough and highlight.
  await setDoc(page, "a ~~gone~~ and ==key== here\nx==1 && y==2", 0);
  await setCursor(page, 0);
  await page.waitForTimeout(100);
  check("~~text~~ is struck through, its marks hidden", (await page.locator(".md-strike").innerText()) === "gone");
  check("==text== is highlighted", (await page.locator(".md-highlight").first().innerText()) === "key");
  check("x==1 && y==2 is not highlighted (== inside words)", (await page.locator(".md-highlight").count()) === 1);
  await setDoc(page, "word", 0);
  await setCursor(page, 0, 4);
  await key("Control+Shift+x");
  check("Ctrl+Shift+X strikes the selection", (await docText(page)) === "~~word~~");
  await key("Control+Shift+x");
  check("…and again takes it off", (await docText(page)) === "word");
  await key("Control+Shift+h");
  check("Ctrl+Shift+H highlights the selection", (await docText(page)) === "==word==");

  // Tables.
  const table = "intro\n| Host | Port |\n| :--- | ---: |\n| `db` | 5432 |\n| a\\|b | **80** |\nafter";
  await setDoc(page, table, 0);
  await page.waitForTimeout(100);
  check("a table is drawn as a table while the cursor is elsewhere", (await page.locator(".md-table table").count()) === 1);
  check("header, rows and cells", JSON.stringify(await page.locator(".md-table th").allInnerTexts()) === JSON.stringify(["Host", "Port"]) &&
    JSON.stringify(await page.locator(".md-table td").allInnerTexts()) === JSON.stringify(["db", "5432", "a|b", "80"]));
  check("cells show code and bold, and \\| is a pipe", (await page.locator(".md-table td code").innerText()) === "db" &&
    (await page.locator(".md-table td strong").innerText()) === "80");
  check("the delimiter row sets the alignment", (await page.locator(".md-table th").nth(1).evaluate((el) => el.style.textAlign)) === "right");
  await page.locator(".md-table td").nth(3).click();
  await page.waitForTimeout(100);
  const cursorLine = await view(page, "return view.state.doc.lineAt(view.state.selection.main.head).number");
  check("a click shows the table as text, the cursor on the clicked row", (await page.locator(".md-table").count()) === 0 &&
    (await page.locator(".md-table-raw").count()) === 4 && cursorLine === 5);
  await setCursor(page, 0);
  await page.waitForTimeout(100);
  check("leaving it draws it again", (await page.locator(".md-table table").count()) === 1);
  check("the file keeps the text", (await docText(page)) === table);
  await setDoc(page, "| not | a table |\nno delimiter row", 0);
  check("rows without a delimiter row stay text", (await page.locator(".md-table").count()) === 0);
  await setDoc(page, "```\n| a | b |\n| - | - |\n```\n", 0);
  check("a table in a code block stays code", (await page.locator(".md-table").count()) === 0);
  await setDoc(page, "x\n");
  await page.keyboard.type("/table");
  await key("Enter");
  await page.keyboard.type("Host");
  check("the slash menu's Table writes a table to fill in, the first header selected",
    (await docText(page)) === "x\n| Host | Column 2 |\n| --- | --- |\n|  |  |\n");

  // The notes list, grouped by day.
  await key("Control+l");
  await page.locator(".note-list").waitFor();
  await page.waitForTimeout(150);
  const groups = await page.locator(".note-list li.note-group").allInnerTexts();
  check("the list is grouped: Today, Yesterday, Previous 7 days, Earlier",
    JSON.stringify(groups.map((g) => g.toLowerCase())) === JSON.stringify(["today", "yesterday", "previous 7 days", "earlier"]));
  await key("ArrowDown");
  check("↓ skips the group labels to the next note", (await page.locator(".note-list li.selected .note-row-title").innerText()) === "Yesterday note");
  await page.keyboard.type("note");
  await page.waitForTimeout(150);
  check("a filtered list has no groups", (await page.locator(".note-list li.note-group").count()) === 0);

  await browser.close();
  process.exit(failed ? 1 : 0);
})();
