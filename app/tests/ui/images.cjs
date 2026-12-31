// Notes: pasting an image saves it and writes its line; image lines in the
// attachments folder are drawn, others stay text; Ctrl+click opens one.
// The Tauri bridge is stubbed. The image is a 1x1 PNG, no real data.
const { chromium } = require("playwright");

const stub = () => {
  const png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
  const bytes = () => Uint8Array.from(atob(png), (c) => c.charCodeAt(0)).buffer;
  window.__saved = [];
  window.__reads = [];
  window.__opened = [];
  let id = 0;
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "popup" }, currentWebview: { windowLabel: "popup", label: "popup" } },
    transformCallback: () => { id += 1; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args, options) => {
      switch (cmd) {
        case "status":
          return { state: "unlocked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J",
            notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: "notes", showKeyTips: false,
            notesFormatting: true, quickUnlock: false };
        case "plugin:event|listen": return args.handler;
        case "open_notes":
          return { folder: "C:\\fake\\notes", synced: false,
            note: { name: "a.md", text: "# Plan\nfirst line", format: { crlf: false, bom: false },
              stamp: { modifiedUs: Date.now() * 1000, len: 10 }, readOnly: false, problem: null } };
        case "write_note": return { name: "a.md", stamp: { modifiedUs: Date.now() * 1000, len: 1 }, keptOther: null };
        case "check_paste": return null;
        case "save_note_image":
          window.__saved.push({ raw: args instanceof Uint8Array, size: args.length, offset: options?.headers?.["utc-offset"] });
          return "2026-12-31-101500.png";
        case "read_note_image":
          window.__reads.push(args.name);
          if (args.name === "gone.png") throw { code: "notFound", message: "gone.png is not in the attachments folder" };
          return bytes();
        case "open_note_image": window.__opened.push(args.name); return null;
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
// A paste event as the browser sends it, with an image file and/or text.
const paste = (page, { image, text }) => page.evaluate(([image, text]) => {
  const data = new DataTransfer();
  if (text) data.setData("text/plain", text);
  if (image) {
    const png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
    const bytes = Uint8Array.from(atob(png), (c) => c.charCodeAt(0));
    data.items.add(new File([bytes], "image.png", { type: "image/png" }));
  }
  document.querySelector(".cm-content").dispatchEvent(new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }));
}, [image, text]);

(async () => {
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 640, height: 600 }, colorScheme: "dark" });
  await page.addInitScript(stub);
  await page.goto(process.argv[2]);
  await page.getByLabel("Note", { exact: true }).waitFor();
  await page.waitForTimeout(300);

  // A screenshot pasted at the end of a line goes on a line of its own.
  await view(page, "view.focus()");
  await setDoc(page, "# Plan\nfirst line");
  await paste(page, { image: true });
  await page.waitForTimeout(200);
  const saved = await page.evaluate(() => window.__saved);
  check("the image is sent as raw bytes with the UTC offset", saved.length === 1 && saved[0].raw && saved[0].size > 50 && /^-?\d+$/.test(saved[0].offset));
  check("its line is written below the text", (await docText(page)) === "# Plan\nfirst line\n![](attachments/2026-12-31-101500.png)\n");
  check("the cursor is on the line after it", (await view(page, "return view.state.selection.main.head")) === (await docText(page)).length);
  check("the notice says it is not encrypted", /not encrypted/.test(await page.locator(".note-bar, .message, [role=status]").first().innerText().catch(() => "")) ||
    /not encrypted/.test(await page.locator("body").innerText()));
  await page.waitForTimeout(200);
  check("with the cursor elsewhere the image is drawn", await page.locator(".md-image img").count() === 1);
  check("the image line is not counted as words", /· 3 words$/.test(await page.locator(".note-details").innerText()));
  check("its bytes are loaded as a blob URL", (await page.locator(".md-image img").getAttribute("src"))?.startsWith("blob:"));

  // Pasted on an empty line, no extra blank line is left.
  await setDoc(page, "a\n\nb", 2);
  await paste(page, { image: true });
  await page.waitForTimeout(200);
  check("on an empty line the image takes that line", (await docText(page)) === "a\n![](attachments/2026-12-31-101500.png)\nb");

  // In the middle of a line, the line is split.
  await setDoc(page, "left right", 4);
  await paste(page, { image: true });
  await page.waitForTimeout(200);
  check("in the middle of a line the line is split", (await docText(page)) === "left\n![](attachments/2026-12-31-101500.png)\n right");

  // Text copied with pictures (a web page) pastes as text only.
  const before = (await page.evaluate(() => window.__saved.length));
  await setDoc(page, "");
  await paste(page, { image: true, text: "copied words" });
  await page.waitForTimeout(200);
  check("text with an image pastes as text", (await docText(page)) === "copied words");
  check("and saves no image", (await page.evaluate(() => window.__saved.length)) === before);

  // Only whole lines in the attachments folder are drawn.
  await setDoc(page, "# T\n![Login](attachments/shot.png)\n![](https://example.com/a.png)\nsee ![](attachments/b.png)\n```\n![](attachments/code.png)\n```\nend", 0);
  await page.waitForTimeout(250);
  check("one image is drawn", await page.locator(".md-image img").count() === 1);
  check("its alt text is the caption", (await page.locator(".md-image figcaption").innerText()) === "Login");
  const reads = await page.evaluate(() => window.__reads);
  check("web addresses are never loaded", !reads.some((n) => n.includes("example")) && !reads.includes("a.png"));
  check("images inside code blocks stay text", !reads.includes("code.png"));

  // Clicking the image shows its line to edit; the cursor leaves, it comes back.
  await page.locator(".md-image").click();
  await page.waitForTimeout(150);
  check("a click shows the Markdown line", await page.locator(".md-image").count() === 0 && (await page.locator(".cm-line", { hasText: "![Login](attachments/shot.png)" }).count()) === 1);
  check("with the cursor on that line", (await view(page, "return view.state.doc.lineAt(view.state.selection.main.head).number")) === 2);
  await view(page, "view.dispatch({ selection: { anchor: 0 } })");
  await page.waitForTimeout(150);
  check("moving away draws it again", await page.locator(".md-image img").count() === 1);

  // Ctrl+click opens the image in the viewer.
  const headBefore = await view(page, "return view.state.selection.main.head");
  await page.locator(".md-image").click({ modifiers: ["Control"] });
  await page.waitForTimeout(150);
  check("Ctrl+click opens the image", (await page.evaluate(() => window.__opened)).join() === "shot.png");
  const headAfter = await view(page, "return view.state.selection.main.head");
  check("and leaves the cursor where it was", headAfter === headBefore);

  // A missing image says so instead of a broken picture.
  await setDoc(page, "# T\n![](attachments/gone.png)", 0);
  await page.waitForTimeout(250);
  check("a missing image says it is not found", /Image not found: gone\.png/.test(await page.locator(".md-image").innerText()));

  // With formatting off, the line is plain Markdown.
  await page.locator(".note-format-toggle, [aria-label='Format Markdown'], [title*='Format']").first().click().catch(() => {});
  await page.waitForTimeout(200);
  const formattedNow = await page.locator(".note-formatted").count();
  if (formattedNow === 0) {
    check("formatting off shows the Markdown text", await page.locator(".md-image").count() === 0 && (await page.locator(".cm-line", { hasText: "![](attachments/gone.png)" }).count()) === 1);
  } else {
    check("formatting toggle found", false);
  }

  await browser.close();
  if (failed) {
    console.log(`${failed} failed`);
    process.exit(1);
  }
})();
