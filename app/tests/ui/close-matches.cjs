// Close matches in Search (docs/decisions/0010): their own section under a
// heading, the loosened letters underlined, nothing selected when they are
// all there is, and ↓ to pick one. The Tauri bridge is stubbed with fake data.
const { chromium } = require("playwright");

const stub = () => {
  window.__calls = [];
  let id = 0;
  const row = (key, extra) => ({ key, highlights: [[], [], []], kind: "text", secret: true, expired: false,
    preview: null, pickedFor: null, ...extra });
  const results = {
    // A typo: only close matches.
    "postgers pw": { items: [], close: [
      row("postgres.local.password", { highlights: [[0, 1, 2, 3, 4, 5, 6, 7], [], [0, 4]], loose: [[0, 1, 2, 3, 4, 5, 6, 7], [], []] }),
    ] },
    // One main result, then a close match with a word left over.
    "stripe sec prod": { items: [row("stripe.prod.secret_key")], close: [
      row("stripe.test.secret_key", { unmatched: "prod" }),
    ] },
  };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "popup" }, currentWebview: { windowLabel: "popup", label: "popup" } },
    transformCallback: () => { id += 1; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      if (cmd === "copy" || cmd === "paste_value") window.__calls.push([cmd, args]);
      switch (cmd) {
        case "status":
          return { state: "unlocked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J",
            notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: "find", showKeyTips: false,
            notesFormatting: true, enterPastes: false, quickUnlock: false };
        case "plugin:event|listen": return args.handler;
        case "search": {
          const found = results[args.query] ?? { items: [row("acme.dev.token")], close: [] };
          return { ...found, filters: [] };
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

(async () => {
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 640, height: 440 }, colorScheme: "dark" });
  await page.addInitScript(stub);
  page.on("pageerror", (e) => { if (!e.message.includes("unregisterListener")) { failed += 1; console.log("pageerror", e.message); } });
  await page.goto(process.argv[2]);
  const box = page.getByLabel("Search", { exact: true });
  await box.waitFor();
  const calls = () => page.evaluate(() => window.__calls.splice(0));
  const legend = () => page.locator(".legend").innerText();

  // Only close matches: a heading instead of "No matches", nothing selected.
  await box.fill("postgers pw");
  await page.locator(".results li.close").first().waitFor();
  await page.waitForTimeout(150);
  check("a heading replaces No matches", (await page.locator(".close-heading").textContent()).includes("Close matches")
    && (await page.locator(".results li.empty").count()) === 0);
  check("the typo's letters are underlined", (await page.locator(".results li.close .match.loose").count()) === 8);
  check("nothing is selected", (await page.locator(".results li.selected").count()) === 0);
  check("the legend says how to pick one", (await legend()).includes("to pick a close match"));
  if (shots) await page.screenshot({ path: `${shots}/close-matches-dark.png` });
  await page.keyboard.press("Enter");
  check("Enter does nothing with no selection", (await calls()).length === 0);
  await page.keyboard.press("ArrowDown");
  check("↓ selects the close match", (await page.locator(".results li.close.selected").count()) === 1);
  await page.keyboard.press("Enter");
  const sent = await calls();
  check("using a close match sends the query", sent.length === 1 && sent[0][0] === "copy"
    && sent[0][1].key === "postgres.local.password" && sent[0][1].query === "postgers pw");

  // A main result first, selected; ↓ moves into the close matches.
  await box.fill("stripe sec prod");
  await page.locator(".results li.close").first().waitFor();
  await page.waitForTimeout(150);
  const rows = page.locator(".results li");
  check("the main result comes first and is selected", (await rows.nth(0).getAttribute("class")).includes("selected")
    && (await rows.nth(0).innerText()).includes("stripe.prod.secret_key"));
  check("the left-over word is noted", (await page.locator(".results li.close .picked").innerText()) === "no match for prod");
  await page.keyboard.press("ArrowDown");
  check("↓ moves past the heading into close matches",
    (await page.locator(".results li.selected").innerText()).includes("stripe.test.secret_key"));
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("ArrowUp");
  check("↑ stops at the first main result",
    (await page.locator(".results li.selected").innerText()).includes("stripe.prod.secret_key"));
  if (shots) await page.screenshot({ path: `${shots}/close-matches-mixed-dark.png` });

  // Enough main results: no section.
  await box.fill("acme");
  await page.waitForTimeout(200);
  check("no section without close matches", (await page.locator(".close-heading").count()) === 0);

  await browser.close();
  process.exit(failed ? 1 : 0);
})();
