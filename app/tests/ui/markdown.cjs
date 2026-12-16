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
        case "copy_text": window.__copied = args.text; return null;
        case "search":
          return { items: keys.filter((key) => key.includes(args.query))
            .map((key) => ({ key, highlights: [], kind: "text", secret: false, expired: false, preview: null })), close: [], filters: [] };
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

  // The editor's view, to place the cursor and read where it is.
  const setCursor = (from, to = from) => page.evaluate(([anchor, head]) => {
    document.querySelector(".cm-content").cmTile.root.view.dispatch({ selection: { anchor, head } });
  }, [from, to]);
  const cursor = () => page.evaluate(() => document.querySelector(".cm-content").cmTile.root.view.state.selection.main.head);
  const paste = (text) => page.evaluate((pasted) => {
    const data = new DataTransfer();
    data.setData("text/plain", pasted);
    document.querySelector(".cm-content").dispatchEvent(new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }));
  }, text);
  const lineText = (selector) => page.locator(selector).first().innerText();
  let text = "";

  await type("# Release plan");
  await key("Enter");
  check("# makes a heading, and the # is hidden", (await page.locator(".cm-line.md-h1").count()) === 1 &&
    (await lineText(".cm-line.md-h1")) === "Release plan");

  await type("- build");
  await key("Enter");
  check("Enter in a bullet list starts the next bullet", (await docText(page)).endsWith("- build\n- "));
  await type("test");
  await key("Tab");
  await key("Enter");
  await key("Tab");
  await type("deep");
  check("bullets show a dot, a ring and a square by level", (await docText(page)).endsWith("- build\n\t- test\n\t\t- deep") &&
    (await page.locator(".md-bullet-0").count()) === 1 && (await page.locator(".md-bullet-1").count()) === 1 &&
    (await page.locator(".md-bullet-2").count()) === 1);
  await key("Enter");
  await key("Enter");
  check("Enter on an empty bullet ends the list", (await docText(page)).endsWith("\t\t- deep\n"));

  await type("1. tag");
  await key("Enter");
  check("a numbered list counts on", (await docText(page)).endsWith("1. tag\n2. "));
  await type("check notes");
  await key("Tab");
  check("Tab makes a sub point that starts at 1", (await docText(page)).endsWith("1. tag\n\t1. check notes"));
  await key("Enter");
  await type("check store");
  await key("Enter");
  await key("Tab");
  await type("sign");
  const numbers = await page.locator(".md-number").allInnerTexts();
  check("sub points show a, b and then i (the file keeps 1, 2)",
    (await docText(page)).endsWith("1. tag\n\t1. check notes\n\t2. check store\n\t\t1. sign") &&
    numbers.join(" ") === "1. a. b. i.");
  await key("Shift+Tab");
  await key("Shift+Tab");
  check("Shift+Tab moves it back out with the next number",
    (await docText(page)).endsWith("1. tag\n\t1. check notes\n\t2. check store\n2. sign"));
  await setCursor((await docText(page)).indexOf("2. check store"));
  await key("Alt+ArrowUp");
  check("Alt+Up moves a line and numbers the list again",
    (await docText(page)).endsWith("1. tag\n\t1. check store\n\t2. check notes\n2. sign"));
  await key("Control+End");
  await key("Enter");
  await key("Enter");

  await type("- gone");
  await key("Home");
  check("the cursor never goes into a hidden mark", (await cursor()) === (await docText(page)).length - 4);
  await key("Backspace");
  check("Backspace at the start of an item takes the bullet away", (await docText(page)).endsWith("\ngone"));
  await key("End");
  await key("Enter");

  await type("[] publish");
  check("[] and a space make a checkbox", (await docText(page)).endsWith("\n- [ ] publish"));
  await key("Control+Enter");
  check("Ctrl+Enter ticks it", (await docText(page)).endsWith("- [x] publish") && (await page.locator(".md-checkbox.checked").count()) === 1);
  if (shots) await page.screenshot({ path: `${shots}/markdown-checked-${process.env.SCHEME || "dark"}.png` });
  await page.locator(".md-checkbox").click();
  check("clicking the box unticks it", (await docText(page)).endsWith("- [ ] publish"));
  await key("Enter");
  check("Enter after a checkbox starts another", (await docText(page)).endsWith("- [ ] publish\n- [ ] "));
  await key("Enter");

  await type("one");
  await key("Enter");
  await type("two");
  text = await docText(page);
  await setCursor(text.length - 7, text.length);
  await key("Control+Enter");
  check("Ctrl+Enter makes every selected line a checkbox", (await docText(page)).endsWith("\n- [ ] one\n- [ ] two"));
  await key("Control+Enter");
  check("and ticks them all", (await docText(page)).endsWith("\n- [x] one\n- [x] two"));
  await key("Control+Enter");
  check("and unticks them when all are ticked", (await docText(page)).endsWith("\n- [ ] one\n- [ ] two"));
  await key("Control+End");
  await key("Enter");
  await key("Enter");

  await type("# ");
  check("an empty heading shows a hint", (await page.locator(".md-hint").innerText()) === "Heading 1");
  await key("Backspace");
  check("Backspace takes the heading mark away", (await page.locator(".md-hint").count()) === 0 && (await docText(page)).endsWith("\n"));

  await type("- item");
  await key("Shift+Enter");
  await type("more");
  check("Shift+Enter in a list item starts a line under its text", (await docText(page)).endsWith("\n- item\n  more"));
  await key("Enter");
  await type("> keep the old keys");
  await key("Shift+Enter");
  await type("and the new ones");
  check("Shift+Enter in a quote continues it", (await docText(page)).endsWith("\n> keep the old keys\n> and the new ones") &&
    (await page.locator(".cm-line.md-quote").count()) === 2);
  await key("Enter");
  check("Enter leaves the quote", (await docText(page)).endsWith("> and the new ones\n"));
  await type("---");
  await key("Enter");
  check("a quote and a rule", (await lineText(".cm-line.md-quote")) === "keep the old keys" &&
    (await page.locator(".cm-line.md-rule").count()) === 1 && (await lineText(".cm-line.md-rule")).trim() === "");

  await type("ship **today** with `make` and *care*");
  const styled = page.locator(".cm-line", { hasText: "ship" });
  check("inline marks show only next to the cursor", (await page.locator(".md-bold").innerText()) === "today" &&
    (await page.locator(".md-code-inline").innerText()) === "make" &&
    (await styled.innerText()) === "ship today with make and *care*");
  await type(" ok");
  check("and hide when it moves on", (await styled.innerText()) === "ship today with make and care ok" &&
    (await page.locator(".md-italic").innerText()) === "care");
  await key("Enter");
  await type("plain word");
  await key("Control+Shift+ArrowLeft");
  await key("Control+i");
  check("Ctrl+I puts * around the selection", (await docText(page)).endsWith("\nplain *word*"));
  await key("Control+i");
  await key("Control+b");
  check("and takes them off again; Ctrl+B adds **", (await docText(page)).endsWith("\nplain **word**"));
  await key("End");
  await key("Enter");

  // Code blocks.
  await type("```json");
  await key("Enter");
  text = await docText(page);
  check("Enter on a fence adds the closing fence and a line after it",
    text.endsWith("```json\n\n```\n") && (await cursor()) === text.length - 5);
  await type("- x");
  await key("Enter");
  check("list helpers are off in code", (await docText(page)).endsWith("```json\n- x\n\n```\n") &&
    (await page.locator(".md-code .md-bullet").count()) === 0);
  for (let i = 0; i < 4; i += 1) await key("Backspace");
  await type("  ");
  await paste('{\n      "id": 12345678901234567890,\n      "ok": true\n    }');
  const fitted = '```json\n  {\n    "id": 12345678901234567890,\n    "ok": true\n  }\n```\n';
  check("a paste in code is fitted to the line's indent", (await docText(page)).endsWith(fitted));
  await key("Control+z");
  const raw = '```json\n  {\n      "id": 12345678901234567890,\n      "ok": true\n    }\n```\n';
  check("Ctrl+Z brings back the paste as it was", (await docText(page)).endsWith(raw));
  await key("Control+Shift+F");
  check("Ctrl+Shift+F lays out the JSON, keeping the number as written", (await docText(page)).endsWith(fitted));

  text = await docText(page);
  await setCursor(text.indexOf('"ok": true') + 10);
  await key("Enter");
  check("Enter in code keeps the indent", (await docText(page)).includes('"ok": true\n    \n  }'));
  await key("Control+z");
  text = await docText(page);
  await setCursor(text.indexOf('    "id"'), text.indexOf('"ok": true') + 10);
  await key("Tab");
  check("Tab indents the selected lines by the block's step", (await docText(page)).includes('\n      "id": 1') &&
    (await docText(page)).includes('\n      "ok": true'));
  await key("Shift+Tab");
  await key("Shift+Tab");
  check("Shift+Tab outdents them", (await docText(page)).includes('\n  "id": 1') && (await docText(page)).includes('\n  "ok": true'));
  await key("Tab");

  await key("Control+End");
  check("the fences show as a bar with the language", (await page.locator(".md-fence-bar").count()) === 1 &&
    (await page.locator(".md-fence-lang").innerText()).toLowerCase() === "json" &&
    !(await page.locator(".md-code-open").innerText()).includes("```"));
  if (shots) await page.screenshot({ path: `${shots}/markdown-${process.env.SCHEME || "dark"}.png` });
  await page.locator(".md-fence-copy").click();
  await page.waitForTimeout(50);
  check("the copy button copies the code through the app", (await page.evaluate(() => window.__copied)) ===
    '  {\n    "id": 12345678901234567890,\n    "ok": true\n  }' && (await page.locator(".md-fence-copy").innerText()) === "Copied");
  await key("Backspace");
  await key("ArrowDown");
  check("Down on a closing fence at the end adds a line", (await docText(page)).endsWith("  }\n```\n") &&
    (await cursor()) === (await docText(page)).length);

  await type("```sh");
  await key("Enter");
  await type("ls");
  const before = await docText(page);
  check("a block at the end gets its closing fence", before.endsWith("```sh\nls\n```\n"));
  await key("Control+Shift+C");
  await page.waitForTimeout(50);
  check("Ctrl+Shift+C copies the block the cursor is in", (await page.evaluate(() => window.__copied)) === "ls" &&
    (await page.getByText("Copied the code block.").count()) === 1);
  await key("Home");
  await key("Backspace");
  check("Backspace at the start of the code takes the fences away", (await docText(page)) === before.slice(0, -"```sh\nls\n```\n".length) + "ls\n");
  await key("Control+z");
  check("Ctrl+Z puts them back", (await docText(page)) === before);
  const open = before.length - "```sh\nls\n```\n".length;
  await setCursor(open, open + 1);
  await key("Backspace");
  check("taking one backtick off keeps the closing fence", (await docText(page)).endsWith("``sh\nls\n```\n"));
  await key("Control+z");
  await setCursor(open, open + 5);
  await key("Backspace");
  check("taking the whole opening fence off removes the closing one", (await docText(page)) === before.slice(0, open) + "\nls\n");
  await key("Control+z");
  check("Ctrl+Z brings both back in one step", (await docText(page)) === before);
  // As typed: a new block, Up to its fence, then Backspace three times.
  await setCursor(before.length - "\nls\n```\n".length);
  for (let i = 0; i < 5; i += 1) await key("Backspace");
  check("taking the backticks off one at a time removes the closing fence too",
    (await docText(page)) === before.slice(0, open) + "\nls\n");
  await key("Control+End");
  await key("Enter");
  await type("```");
  await key("Enter");
  await key("ArrowUp");
  await key("End");
  for (let i = 0; i < 3; i += 1) await key("Backspace");
  text = await docText(page);
  check("the same on a new empty block, typed as in the bug report", text.endsWith("\nls\n\n\n\n") &&
    !text.slice(text.lastIndexOf("\nls\n")).includes("`"));
  await key("Control+End");

  const toggle = page.getByRole("button", { name: "Format Markdown" });
  await toggle.click();
  await page.waitForTimeout(100);
  check("the header button turns formatting off and saves the setting",
    (await page.locator(".md-h, .md-bullet, .md-checkbox").count()) === 0 &&
    (await page.evaluate(() => window.__formatting)).join() === "false" && (await toggle.getAttribute("aria-pressed")) === "false");
  if (shots) await page.screenshot({ path: `${shots}/markdown-plain-dark.png` });
  await type("- plain");
  await key("Enter");
  check("list helpers still work with formatting off", (await docText(page)).endsWith("- plain\n- "));
  await key("Enter");

  // The key list near the bottom opens above the cursor, whole.
  for (let i = 0; i < 6; i += 1) await key("Enter");
  await type("@acme");
  await page.waitForTimeout(200);
  const box = await page.locator(".key-picker").boundingBox();
  const caretTop = await page.evaluate(() => getSelection().getRangeAt(0).getBoundingClientRect().top);
  check("near the bottom the key list opens above the cursor, whole",
    box && box.y + box.height <= 440 && box.y + box.height <= caretTop &&
    (await page.locator(".key-picker li .key").count()) === 3);
  if (shots) await page.screenshot({ path: `${shots}/picker-above-dark.png` });

  await browser.close();
  process.exit(failed ? 1 : 0);
})();
