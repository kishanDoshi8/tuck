// Markdown in notes: list helpers, formatting and its setting, and the key
// list near the bottom of the window, with the Tauri bridge stubbed. Fake values only.
const { chromium } = require("playwright");

const stub = () => {
  window.__calls = [];
  window.__formatting = [];
  const keys = ["acme.prod.host", "acme.prod.db_password", "acme.staging.url"];
  let id = 0;
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "popup" }, currentWebview: { windowLabel: "popup", label: "popup" } },
    transformCallback: () => { id += 1; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      window.__calls.push(cmd);
      switch (cmd) {
        case "status":
          return { state: "unlocked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J",
            notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: "notes", showKeyTips: false,
            notesFormatting: true, quickUnlock: false };
        case "plugin:event|listen": return args.handler;
        case "open_notes": return { folder: "C:\\fake\\notes", synced: false, note: null };
        case "write_note": return { name: "n.md", stamp: { modifiedUs: 2, len: 1 }, keptOther: null };
        case "check_paste": return null;
        case "set_notes_formatting": window.__formatting.push(args.on); return null;
        case "search":
          return { items: keys.filter((key) => key.includes(args.query))
            .map((key) => ({ key, highlights: [], kind: "text", secret: false, expired: false, preview: null })), filters: [] };
        default: return null;
      }
    },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
};

const shots = process.argv[3];
let failed = 0;
const check = (name, ok) => { if (!ok) failed += 1; console.log(`${ok ? "PASS" : "FAIL"}  ${name}`); };
// The editor's text. With formatting on, the page shows • for -, so this
// reads CodeMirror's own document (through its internal DOM link, as
// EditorView.findFromDOM does).
const docText = (page) => page.evaluate(() => document.querySelector(".cm-content").cmTile.root.view.state.doc.toString());

(async () => {
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 640, height: 440 }, colorScheme: process.env.SCHEME || "dark" });
  await page.addInitScript(stub);
  page.on("pageerror", (e) => { if (!e.message.includes("unregisterListener")) { failed += 1; console.log("pageerror", e.message); } });
  await page.goto(process.argv[2]);
  await page.getByLabel("Note", { exact: true }).waitFor();
  await page.waitForTimeout(300);
  const key = (k) => page.keyboard.press(k);
  const type = (t) => page.keyboard.type(t);

  await type("# Release plan");
  await key("Enter");
  check("# makes a heading", (await page.locator(".cm-line.md-h1").count()) === 1);

  await type("- build");
  await key("Enter");
  check("Enter in a bullet list starts the next bullet", (await docText(page)).endsWith("- build\n- "));
  await type("test");
  await key("Enter");
  await key("Enter");
  check("Enter on an empty bullet ends the list", (await docText(page)).endsWith("- build\n- test\n"));
  check("bullets show as dots", (await page.locator(".md-bullet").count()) === 2);

  await type("1. tag");
  await key("Enter");
  check("a numbered list counts on", (await docText(page)).endsWith("1. tag\n2. "));
  await type("check notes");
  await key("Tab");
  check("Tab makes a sub point that starts at 1", (await docText(page)).endsWith("1. tag\n\t1. check notes"));
  await key("Enter");
  await type("check store");
  check("the sub list counts on", (await docText(page)).endsWith("\t1. check notes\n\t2. check store"));
  await key("Shift+Tab");
  check("Shift+Tab moves it back out with the next number", (await docText(page)).endsWith("1. tag\n\t1. check notes\n2. check store"));
  await key("Enter");
  await key("Enter");

  await type("[] publish");
  check("[] and a space make a checkbox", (await docText(page)).endsWith("\n- [ ] publish"));
  await key("Control+Enter");
  check("Ctrl+Enter ticks it", (await docText(page)).endsWith("- [x] publish") && (await page.locator(".md-checkbox.checked").count()) === 1);
  if (shots) await page.screenshot({ path: `${shots}/markdown-checked-light.png` });
  await page.locator(".md-checkbox").click();
  check("clicking the box unticks it", (await docText(page)).endsWith("- [ ] publish"));
  await key("Enter");
  check("Enter after a checkbox starts another", (await docText(page)).endsWith("- [ ] publish\n- [ ] "));
  await key("Enter");

  await type("```");
  await key("Enter");
  await type("# not a heading");
  await key("Enter");
  await type("```");
  await key("Enter");
  check("lines in a code block are not formatted", (await page.locator(".cm-line.md-h1").count()) === 1 &&
    (await page.locator(".cm-line.md-code").count()) === 3);
  await type("ship **today** with `make`");
  check("bold and inline code", (await page.locator(".md-bold").innerText()) === "today" &&
    (await page.locator(".md-code-inline").innerText()) === "`make`");
  if (shots) await page.screenshot({ path: `${shots}/markdown-dark.png` });

  const toggle = page.getByRole("button", { name: "Format Markdown" });
  await toggle.click();
  await page.waitForTimeout(100);
  check("the header button turns formatting off and saves the setting",
    (await page.locator(".md-h, .md-bullet, .md-checkbox").count()) === 0 &&
    (await page.evaluate(() => window.__formatting)).join() === "false" && (await toggle.getAttribute("aria-pressed")) === "false");
  if (shots) await page.screenshot({ path: `${shots}/markdown-plain-dark.png` });
  await key("Enter");
  await type("- plain");
  await key("Enter");
  check("list helpers still work with formatting off", (await docText(page)).endsWith("- plain\n- "));
  await key("Enter");

  // The key list near the bottom opens above the cursor, whole.
  for (let i = 0; i < 6; i += 1) await key("Enter");
  await type("@acme");
  await page.waitForTimeout(200);
  const box = await page.locator(".key-picker").boundingBox();
  const cursor = await page.evaluate(() => getSelection().getRangeAt(0).getBoundingClientRect().top);
  check("near the bottom the key list opens above the cursor, whole",
    box && box.y + box.height <= 440 && box.y + box.height <= cursor &&
    (await page.locator(".key-picker li .key").count()) === 3);
  if (shots) await page.screenshot({ path: `${shots}/picker-above-dark.png` });

  await browser.close();
  process.exit(failed ? 1 : 0);
})();
