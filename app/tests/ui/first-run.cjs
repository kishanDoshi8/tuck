// The first-time guide (empty vault) and the create form's note, with the Tauri
// bridge stubbed. Fake data only.
const { chromium } = require("playwright");

const stub = ({ label, state, empty }) => {
  window.__args = [];
  const callbacks = {};
  let id = 0;
  const items = empty ? [] : [
    { key: "home.router.ip", highlights: [[], [], []], kind: "ip", secret: false, expired: false, preview: "192.0.2.1" },
  ];
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label }, currentWebview: { windowLabel: label, label } },
    transformCallback: (cb) => { id += 1; callbacks[id] = cb; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      window.__args.push([cmd, args]);
      switch (cmd) {
        case "status":
          return { state, vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J",
            notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: "find", showKeyTips: false, quickUnlock: false };
        case "plugin:event|listen": return args.handler;
        case "search": return { items: args.query.trim() === "zzz" ? [] : items, close: [], filters: [] };
        case "list_items": return { filters: [], items: items.map(({ preview, ...item }) => item) };
        case "check_save": return { key: args.input || null, error: null, kind: "text", secret: false, expiry: null,
          expiryDate: null, aliases: [], existing: null, suggestions: [] };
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
  const open = async (options, viewport) => {
    const page = await browser.newPage({ viewport, deviceScaleFactor: shots ? 2 : 1, colorScheme: "dark" });
    await page.addInitScript(stub, options);
    page.on("pageerror", (e) => { if (!e.message.includes("unregisterListener")) { failed += 1; console.log("pageerror", e.message); } });
    await page.goto(process.argv[2]);
    return page;
  };
  const popupSize = { width: 640, height: 440 };

  // 1. The create form says a forgotten master password is gone for good.
  let page = await open({ label: "popup", state: "noVault", empty: true }, popupSize);
  await page.getByPlaceholder("New master password").waitFor();
  check("the create form warns that the password cannot be recovered",
    (await page.locator(".create-note").innerText()).includes("cannot be recovered"));
  if (shots) await page.screenshot({ path: `${shots}/first-create.png` });
  await page.close();

  // 2. Popup, empty vault: the guide with the user's own hotkeys.
  page = await open({ label: "popup", state: "unlocked", empty: true }, popupSize);
  const guide = page.getByRole("region", { name: "Get started" });
  await guide.waitFor();
  const text = await guide.innerText();
  const combos = (await guide.locator(".keys").allInnerTexts()).map((t) => t.replace(/\s+/g, ""));
  check("the guide shows the user's save, search and notes hotkeys",
    combos.join(" ") === "CtrlAltJ CtrlAltK CtrlAltN");
  check("the guide offers Ctrl+Tab to try now", text.includes("switches to Save"));
  check("no filter hint for an empty vault", (await page.locator(".filter-hint").count()) === 0);
  if (shots) await page.screenshot({ path: `${shots}/first-search.png` });
  await page.getByLabel("Search", { exact: true }).fill("router");
  await page.waitForTimeout(150);
  check("typing a query hides the guide", (await guide.count()) === 0);
  check("and says No matches", (await page.locator(".results .empty").innerText()) === "No matches");
  await page.close();

  // 3. Popup with an item: no guide; a query with no results says No matches.
  page = await open({ label: "popup", state: "unlocked", empty: false }, popupSize);
  await page.locator(".results li").first().waitFor();
  check("a vault with items shows no guide", (await page.getByRole("region", { name: "Get started" }).count()) === 0);
  await page.getByLabel("Search", { exact: true }).fill("zzz");
  await page.waitForTimeout(150);
  check("no results for a query is not taken for an empty vault",
    (await page.getByRole("region", { name: "Get started" }).count()) === 0
    && (await page.locator(".results .empty").innerText()) === "No matches");
  await page.close();

  // 4. Management window, empty vault: the guide, and Quick add from it.
  page = await open({ label: "manage", state: "unlocked", empty: true }, { width: 1000, height: 700 });
  const manageGuide = page.getByRole("region", { name: "Get started" });
  await manageGuide.waitFor();
  check("the management window shows the guide", (await manageGuide.locator("li").count()) === 3);
  if (shots) await page.screenshot({ path: `${shots}/first-manage.png` });
  await manageGuide.getByRole("button", { name: "Quick add" }).click();
  await page.waitForTimeout(100);
  check("Quick add opens from the guide", (await page.getByRole("region", { name: "Add items" }).count()) === 1);
  await page.close();

  // 5. Management window with an item: the usual empty pane.
  page = await open({ label: "manage", state: "unlocked", empty: false }, { width: 1000, height: 700 });
  await page.getByRole("treeitem").first().waitFor();
  check("a vault with items shows no guide in the management window",
    (await page.getByRole("region", { name: "Get started" }).count()) === 0);
  await page.close();

  await browser.close();
  process.exit(failed ? 1 : 0);
})();
