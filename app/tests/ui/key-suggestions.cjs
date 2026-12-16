// Key suggestions in the save box (docs/decisions/0009, part 2): rows show
// why they are suggested, → takes one and keeps the modifiers typed after the
// key, and Enter saves the key as typed. The Tauri bridge is stubbed.
const { chromium } = require("playwright");

const stub = () => {
  window.__saved = [];
  let id = 0;
  // What check_save would suggest for the key typed so far.
  const suggestionsFor = (typed) => {
    if (typed.startsWith("stripe.production.")) {
      return [
        { key: typed.replace("production", "prod"), note: "instead of production · 12 items", kind: "close" },
        { key: "stripe.production.secret_key", note: "stripe.prod has it", kind: "field" },
      ];
    }
    return [];
  };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "popup" }, currentWebview: { windowLabel: "popup", label: "popup" } },
    transformCallback: () => { id += 1; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      switch (cmd) {
        case "status":
          return { state: "unlocked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J",
            notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: "save", showKeyTips: false, quickUnlock: false };
        case "plugin:event|listen": return args.handler;
        case "start_value": return { text: "fake-secret-value-123", source: "clipboard" };
        case "check_save": {
          const typed = args.input.split(/[@#]/)[0].trim().replace(/^[*!]|[*!]$/g, "");
          return { key: typed || null, error: null, kind: "text", secret: true, expiry: null, expiryDate: null,
            aliases: [], existing: null, suggestions: suggestionsFor(typed) };
        }
        case "save_item": window.__saved.push(args.input); return { key: args.input, clipboardNote: null };
        default: return null;
      }
    },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
};

const shots = process.argv[3];
let failed = 0;
const check = (name, ok) => { if (!ok) failed += 1; console.log(`${ok ? "PASS" : "FAIL"}  ${name}`); };

(async () => {
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 640, height: 440 }, colorScheme: "dark" });
  await page.addInitScript(stub);
  page.on("pageerror", (e) => { if (!e.message.includes("unregisterListener")) { failed += 1; console.log("pageerror", e.message); } });
  await page.goto(process.argv[2]);
  const box = page.getByLabel("Key to save the value under");
  await box.waitFor();
  await page.waitForTimeout(200);

  await box.fill("*stripe.production.webhook @2h");
  await page.locator(".suggestions li").first().waitFor();
  await page.waitForTimeout(100);
  const rows = page.locator(".suggestions li");
  check("a correction says what it replaces", (await rows.nth(0).innerText()).includes("instead of production · 12 items"));
  check("a correction is marked as one", (await rows.nth(0).getAttribute("class")).includes("close"));
  check("a field says where it comes from", (await rows.nth(1).innerText()).includes("stripe.prod has it"));
  if (shots) await page.screenshot({ path: `${shots}/key-suggestions-dark.png` });

  // → takes the selected suggestion only with the caret at the end of the box.
  await box.press("End");
  await box.press("ArrowRight");
  await page.waitForTimeout(100);
  check("→ takes the correction and keeps * and @2h", (await box.inputValue()) === "*stripe.prod.webhook @2h");
  const caret = await box.evaluate((el) => el.selectionStart);
  check("the caret ends up after the key", caret === "*stripe.prod.webhook".length);

  // Enter never takes a suggestion: it saves what is typed.
  await box.fill("stripe.production.webhook");
  await page.locator(".suggestions li").first().waitFor();
  await box.press("Enter");
  await page.waitForTimeout(200);
  const saved = await page.evaluate(() => window.__saved);
  check("Enter saves the key as typed", saved.length === 1 && saved[0] === "stripe.production.webhook");

  await browser.close();
  process.exit(failed ? 1 : 0);
})();
