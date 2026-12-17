// Vault keys in notes: chips, the key list after @ or [[, Backspace and
// click to copy, with the Tauri bridge stubbed. Fake values only.
const { chromium } = require("playwright");

const stub = () => {
  window.__calls = [];
  window.__writes = [];
  window.__copied = [];
  window.__locked = false;
  const keys = ["acme.prod.host", "acme.prod.db_password", "acme.staging.url", "stripe.test.secret_key"];
  let id = 0;
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "popup" }, currentWebview: { windowLabel: "popup", label: "popup" } },
    transformCallback: () => { id += 1; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      window.__calls.push(cmd);
      const locked = () => { throw { code: "locked", message: "The vault is locked" }; };
      switch (cmd) {
        case "status":
          return { state: window.__locked ? "locked" : "unlocked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K",
            saveHotkey: "Ctrl+Alt+J", notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: "notes",
            showKeyTips: false, quickUnlock: false };
        case "plugin:event|listen": return args.handler;
        case "open_notes": return { folder: "C:\\fake\\notes", synced: false, note: { name: "n.md",
          text: "Deploy\nssh to [[acme.prod.host]] first\npassword: → vault: acme.prod.db_password",
          format: { crlf: false, bom: false }, stamp: { modifiedUs: 1, len: 1 }, readOnly: false, problem: null } };
        case "write_note": window.__writes.push(args.text); return { name: "n.md", stamp: { modifiedUs: 2, len: 1 }, keptOther: null };
        case "check_paste": return null;
        case "search": {
          if (window.__locked) locked();
          const words = args.query.toLowerCase().split(".");
          const items = keys.filter((key) => words.every((word) => key.includes(word)))
            .map((key) => ({ key, highlights: [], kind: "text", secret: key.includes("password"), expired: false, preview: null }));
          return { items, close: [], filters: [] };
        }
        case "copy":
          if (window.__locked) locked();
          if (!keys.includes(args.key)) throw { code: "notFound", message: "no such item" };
          window.__copied.push(args.key);
          return 30;
        default: return null;
      }
    },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
};

const shots = process.argv[3];
let failed = 0;
const check = (name, ok) => { if (!ok) failed += 1; console.log(`${ok ? "PASS" : "FAIL"}  ${name}`); };
// The note's text, read from the editor's lines; a chip shows its key, and
// the text behind it is [[key]].
const noteText = (page) => page.evaluate(() => [...document.querySelectorAll(".cm-content .cm-line")]
  .map((line) => {
    const copy = line.cloneNode(true);
    copy.querySelectorAll(".key-chip").forEach((chip) => { chip.textContent = `[[${chip.textContent}]]`; });
    return copy.textContent;
  }).join("\n"));

(async () => {
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 640, height: 440 }, colorScheme: "dark" });
  await page.addInitScript(stub);
  page.on("pageerror", (e) => { if (!e.message.includes("unregisterListener")) { failed += 1; console.log("pageerror", e.message); } });
  await page.goto(process.argv[2]);
  const editor = page.getByLabel("Note", { exact: true });
  await editor.waitFor();
  await page.waitForTimeout(300);
  const chips = () => page.locator(".key-chip").allInnerTexts();
  const picker = page.locator(".key-picker");
  const legend = () => page.locator(".legend").innerText().then((t) => t.replace(/\s+/g, " ").trim());

  check("[[key]] and an old → vault: pointer show as chips",
    JSON.stringify(await chips()) === JSON.stringify(["acme.prod.host", "acme.prod.db_password"]));

  // The cursor starts at the end of the note.
  await page.keyboard.press("Enter");
  await page.keyboard.type("mail admin@exa");
  check("@ inside a word (an email) opens no list", (await picker.count()) === 0);
  await page.keyboard.type(" then @acme");
  await page.waitForTimeout(150);
  check("@ at the start of a word lists matching keys",
    JSON.stringify(await picker.locator("li .key").allInnerTexts()) === JSON.stringify(["acme.prod.host", "acme.prod.db_password", "acme.staging.url"]));
  check("the legend explains the list", (await legend()).startsWith("↵ Insert the key Esc Close the list"));
  if (shots) await page.screenshot({ path: `${shots}/chips-picker-dark.png` });
  await page.keyboard.type(".sta");
  await page.waitForTimeout(150);
  check("typing narrows the list", JSON.stringify(await picker.locator("li .key").allInnerTexts()) === JSON.stringify(["acme.staging.url"]));
  await page.keyboard.press("Enter");
  await page.waitForTimeout(100);
  check("Enter puts the key in as a chip, with a space after it",
    (await noteText(page)).endsWith("mail admin@exa then [[acme.staging.url]] ") && (await picker.count()) === 0);

  await page.keyboard.type("or [[str");
  await page.waitForTimeout(150);
  check("[[ opens the list too", (await picker.locator("li .key").allInnerTexts()).join() === "stripe.test.secret_key");
  await page.keyboard.press("Escape");
  check("Esc closes the list and keeps the popup open", (await picker.count()) === 0 && !(await page.evaluate(() => window.__calls)).includes("hide"));
  await page.keyboard.type("i");
  check("the list stays closed while typing on", (await picker.count()) === 0);
  // Back to just after the chip: "or [[stri" and the space.
  for (let i = 0; i < 10; i += 1) await page.keyboard.press("Backspace");

  await page.keyboard.press("Backspace");
  check("the first Backspace after a chip selects it", (await page.locator(".key-chip.selected").count()) === 1 &&
    (await noteText(page)).endsWith("[[acme.staging.url]]"));
  if (shots) await page.screenshot({ path: `${shots}/chips-selected-dark.png` });
  await page.keyboard.press("Backspace");
  check("the second removes it", (await noteText(page)).endsWith("mail admin@exa then ") && (await chips()).length === 2);
  await page.keyboard.press("Control+z");
  check("Ctrl+Z brings it back", (await chips()).includes("acme.staging.url"));

  await page.locator(".key-chip", { hasText: "acme.prod.host" }).click();
  await page.waitForTimeout(100);
  check("clicking a chip copies its value", (await page.evaluate(() => window.__copied)).join() === "acme.prod.host" &&
    (await page.locator(".notes-view .status").innerText()) === "Copied the value of acme.prod.host · clears in 30 s.");

  await page.waitForTimeout(700);
  const saved = await page.evaluate(() => window.__writes.at(-1) ?? "");
  check("the file keeps the plain text", saved.includes("[[acme.prod.host]]") && saved.includes("→ vault: acme.prod.db_password") &&
    saved.includes("[[acme.staging.url]]"));

  await page.evaluate(() => { window.__locked = true; });
  await page.keyboard.press("Control+End");
  await page.keyboard.type(" @");
  await page.waitForTimeout(150);
  check("while locked the list says so", (await picker.innerText()).includes("The vault is locked. Press Enter to unlock it."));
  await page.keyboard.press("Enter");
  await page.waitForTimeout(200);
  check("and Enter shows the unlock form", (await page.locator(".unlock-view").count()) === 1);

  await browser.close();
  process.exit(failed ? 1 : 0);
})();
