// Notes: web links (Ctrl+click opens), the slash menu and checklist progress
// after headings, with the Tauri bridge stubbed. Fake values only.
const { chromium } = require("playwright");

const stub = () => {
  window.__opened = [];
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
        case "open_notes": return { folder: "C:\\fake\\notes", synced: false, note: null };
        case "write_note": return { name: "n.md", stamp: { modifiedUs: 2, len: 1 }, keptOther: null };
        case "check_paste": return null;
        case "open_link": window.__opened.push(args.link); return null;
        default: return null;
      }
    },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
};

let failed = 0;
const check = (name, ok) => { if (!ok) failed += 1; console.log(`${ok ? "PASS" : "FAIL"}  ${name}`); };
const docText = (page) => page.evaluate(() => document.querySelector(".cm-content").cmTile.root.view.state.doc.toString());
const setDoc = (page, text) => page.evaluate((t) => {
  const view = document.querySelector(".cm-content").cmTile.root.view;
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: t }, selection: { anchor: t.length } });
}, text);

(async () => {
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 640, height: 440 }, colorScheme: "dark" });
  await page.addInitScript(stub);
  page.on("pageerror", (e) => { if (!e.message.includes("unregisterListener")) { failed += 1; console.log("pageerror", e.message); } });
  await page.goto(process.argv[2]);
  await page.getByLabel("Note", { exact: true }).waitFor();
  await page.waitForTimeout(300);
  const key = (k) => page.keyboard.press(k);
  const type = (t) => page.keyboard.type(t);
  const opened = () => page.evaluate(() => window.__opened);

  // Links.
  await setDoc(page, "See https://example.com/docs/a_(b). Or (http://example.com/x), not file:///C:/x or example.com.");
  await page.waitForTimeout(100);
  const links = await page.locator(".note-link").allInnerTexts();
  check("web links are underlined, without the punctuation around them",
    JSON.stringify(links) === JSON.stringify(["https://example.com/docs/a_(b)", "http://example.com/x"]));
  await page.locator(".note-link").first().click();
  check("a plain click on a link opens nothing", (await opened()).length === 0);
  await page.locator(".note-link").first().click({ modifiers: ["Control"] });
  await page.waitForTimeout(100);
  check("Ctrl+click opens the link", JSON.stringify(await opened()) === JSON.stringify(["https://example.com/docs/a_(b)"]));
  check("the note says it opened", (await page.locator(".status").innerText()).includes("Opened https://example.com/docs/a_(b)"));
  check("Ctrl+click did not change the text", (await docText(page)).startsWith("See https://example.com/docs/a_(b). Or"));

  // Slash menu.
  await setDoc(page, "Plan\n");
  await type("/");
  check("/ at the start of a line opens the menu", await page.locator(".slash-menu").isVisible());
  check("the menu lists every block", (await page.locator(".slash-menu li").count()) === 10);
  await type("to");
  check("typing filters by other words too (todo finds Checklist)",
    JSON.stringify(await page.locator(".slash-menu li .slash-label").allInnerTexts()) === JSON.stringify(["Checklist"]));
  await key("Enter");
  await type("Ship it");
  check("Enter writes the block's marks in place of /word", (await docText(page)) === "Plan\n- [ ] Ship it");
  check("the menu is gone after a pick", (await page.locator(".slash-menu").count()) === 0);

  await key("Enter");
  // Enter in a checklist starts the next item; end it to get a plain line.
  await key("Enter");
  await type("/h2");
  await key("ArrowDown");
  await key("Enter");
  await type("Steps");
  check("a heading starts at the margin", (await docText(page)).endsWith("Ship it\n## Steps"));

  await setDoc(page, "1. one\n2. two\n");
  await type("/num");
  await key("Enter");
  check("a numbered item is numbered on from the list it joins", (await docText(page)) === "1. one\n2. two\n3. ");

  await setDoc(page, "x\n");
  await type("/");
  await key("Escape");
  check("Esc closes the menu and keeps the /", (await page.locator(".slash-menu").count()) === 0 && (await docText(page)) === "x\n/");
  check("Esc did not close the popup", await page.getByLabel("Note", { exact: true }).isVisible());

  await setDoc(page, "x\n");
  await type("/usr");
  check("a path matches nothing, so no menu", (await page.locator(".slash-menu").count()) === 0);
  await key("Enter");
  check("…and Enter is a plain line break", (await docText(page)) === "x\n/usr\n");

  await setDoc(page, "a/");
  check("/ inside a word opens nothing", (await page.locator(".slash-menu").count()) === 0);
  await setDoc(page, "```\n");
  await type("/");
  check("/ in a code block opens nothing", (await page.locator(".slash-menu").count()) === 0);

  await setDoc(page, "x\n");
  await type("/code");
  await key("Enter");
  await type("ls");
  check("Code block writes both fences with the cursor inside, and a line after", (await docText(page)) === "x\n```\nls\n```\n");

  // Checklist progress.
  await setDoc(page, "# Trip\n## Pack\n- [x] tent\n- [ ] stove\n\t- [ ] gas\n\tbring a spare\n## Book\n- [x] train\n```\n- [ ] not a task\n```\n# Other\ntext");
  await page.waitForTimeout(100);
  const badges = await page.locator(".md-progress").allInnerTexts();
  check("a heading counts only the checklist right under it (sub items included), not its sub headings' lists",
    JSON.stringify(badges) === JSON.stringify(["1/3", "1/1"]));
  check("a heading with a heading under it shows no count", (await page.locator(".cm-line.md-h1").first().locator(".md-progress").count()) === 0);
  check("a fully ticked list is marked complete", await page.locator(".md-progress").nth(1).evaluate((el) => el.classList.contains("complete")));
  await page.locator(".md-checkbox").nth(1).click();
  await page.waitForTimeout(100);
  check("ticking a box updates the count", JSON.stringify(await page.locator(".md-progress").allInnerTexts()) === JSON.stringify(["2/3", "1/1"]));
  check("a heading with no boxes shows no count", (await page.locator(".cm-line.md-h1").nth(1).locator(".md-progress").count()) === 0);

  // The note from the report: only the heading right above the list counts.
  await setDoc(page, "# Rough Notes\n## Header 2\n### Checklist\n- [x] this is what I need to do\n- [ ] Okay then, lets do it\n- [ ] [[github.personal.password]] update it");
  await page.waitForTimeout(100);
  check("nested headings: only the one right above the checklist shows 1/3",
    JSON.stringify(await page.locator(".md-progress").allInnerTexts()) === JSON.stringify(["1/3"]) &&
    (await page.locator(".cm-line.md-h3 .md-progress").count()) === 1);
  await setDoc(page, "## Tasks\n\n- [ ] one\n- [x] two");
  await page.waitForTimeout(100);
  check("a blank line between the heading and the list: no count", (await page.locator(".md-progress").count()) === 0);
  await setDoc(page, "## Tasks\n- [ ] one\nSome text\n- [x] two\n- [x] three");
  await page.waitForTimeout(100);
  check("text at the margin ends the list; boxes after it do not count",
    JSON.stringify(await page.locator(".md-progress").allInnerTexts()) === JSON.stringify(["0/1"]));

  // Back to a note with ticked boxes for the checks below.
  await setDoc(page, "# Trip\n## Pack\n- [x] tent\n- [x] stove\n- [ ] gas\n## Book\n- [x] train\n- [x] bus\n- [x] car\n# Other\ntext");
  await page.waitForTimeout(100);
  check("the tick is an inline SVG, not a CSS mask (older WebView2 drew a solid square)",
    (await page.locator(".md-checkbox.checked svg.md-tick path").count()) === 5);
  check("the ring is an inline SVG too", (await page.locator(".md-progress svg.md-ring").count()) === 2);

  // Ticking keeps the box's element, so the tick draws in (a transition),
  // and a box finds its own line even after the text above it changed.
  await setDoc(page, "intro\n- [ ] one\n- [ ] two");
  await page.waitForTimeout(100);
  await page.locator(".md-checkbox").nth(1).evaluate((el) => { el.dataset.mark = "kept"; });
  await page.evaluate(() => {
    const view = document.querySelector(".cm-content").cmTile.root.view;
    view.dispatch({ changes: { from: 0, insert: "longer " } });
  });
  await page.locator(".md-checkbox").nth(1).click();
  await page.waitForTimeout(100);
  check("a click ticks the box's own line after edits above it", (await docText(page)) === "longer intro\n- [ ] one\n- [x] two");
  check("ticking keeps the same element", (await page.locator(".md-checkbox").nth(1).getAttribute("data-mark")) === "kept" &&
    (await page.locator(".md-checkbox").nth(1).getAttribute("aria-checked")) === "true");

  await browser.close();
  process.exit(failed ? 1 : 0);
})();
