// Undoing a delete in the management window, with the Tauri bridge stubbed. Fake values only.
const { chromium } = require("playwright");

const stub = () => {
  const callbacks = {};
  let id = 0;
  const now = Date.now();
  window.__keys = ["home.router.ip", "home.wifi.name"];
  window.__undo = null;
  window.__listeners = {};
  window.__emit = (event, payload) => {
    for (const [handler, name] of Object.entries(window.__listeners)) {
      if (name === event) callbacks[handler]({ event, payload, id: 0 });
    }
  };
  const changed = () => setTimeout(() => window.__emit("vault-changed", null), 0);
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "manage" }, currentWebview: { windowLabel: "manage", label: "manage" } },
    transformCallback: (cb) => { id += 1; callbacks[id] = cb; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      switch (cmd) {
        case "status":
          return { state: "unlocked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J",
            notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: "search", showKeyTips: false, quickUnlock: false };
        case "plugin:event|listen": window.__listeners[args.handler] = args.event; return args.handler;
        case "list_items":
          return { filters: [], items: window.__keys.map((key) => ({ key, highlights: key.split(".").map(() => []), kind: "text", secret: false, expired: false })) };
        case "get_item":
          return { key: args.key, kind: "ip", secret: false, expiresAt: null, expired: false, aliases: [], comment: null,
            createdAt: now, updatedAt: now, lastUsedAt: null, preview: "192.0.2.1" };
        case "branch_items": return [];
        case "delete_item":
          window.__keys = window.__keys.filter((key) => key !== args.key);
          window.__undo = { keys: [args.key], expired: false };
          changed();
          return null;
        case "undoable_delete": return window.__undo;
        case "undo_delete": {
          if (!window.__undo) throw { code: "notFound", message: "there is no delete to undo" };
          const restored = window.__undo.keys;
          window.__keys = [...window.__keys, ...restored];
          window.__undo = null;
          changed();
          return restored[0];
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
  const page = await browser.newPage({ viewport: { width: 1000, height: 600 }, colorScheme: "dark" });
  await page.addInitScript(stub);
  page.on("pageerror", (e) => { if (!e.message.includes("unregisterListener")) { failed += 1; console.log("pageerror", e.message); } });
  await page.goto(`${process.argv[2]}?select=home.router.ip`);
  const bar = page.locator(".undo-bar");
  const keys = () => page.evaluate(() => window.__keys);
  const opened = () => page.locator('section[aria-label="Item home.router.ip"]').count();
  const remove = async () => {
    await page.getByRole("button", { name: "Delete…" }).click();
    check("the confirmation says the delete can be undone",
      (await page.locator(".action-bar.danger").innerText()).includes("You can undo it"));
    await page.getByRole("button", { name: "Delete", exact: true }).click();
    await bar.waitFor();
  };

  await page.getByRole("button", { name: "Delete…" }).waitFor();
  check("no undo bar before a delete", (await bar.count()) === 0);
  await remove();
  check("the bar names the deleted item", (await bar.innerText()).includes("Deleted home.router.ip."));
  check("the item is gone from the tree", !(await keys()).includes("home.router.ip"));
  if (shots) await page.screenshot({ path: `${shots}/manage-undo-dark.png` });

  await bar.getByRole("button", { name: "Undo" }).click();
  await page.waitForTimeout(150);
  check("Undo brings the item back and opens it", (await keys()).includes("home.router.ip") && (await bar.count()) === 0 &&
    (await opened()) === 1);

  await remove();
  // Ctrl+Z while typing in the filter box is the box's own undo.
  await page.getByPlaceholder(/Filter/).click();
  await page.keyboard.press("Control+z");
  await page.waitForTimeout(100);
  check("Ctrl+Z in a text field does not undo the delete", !(await keys()).includes("home.router.ip") && (await bar.count()) === 1);
  await page.locator(".main-pane").click({ position: { x: 300, y: 300 } });
  await page.keyboard.press("Control+z");
  await page.waitForTimeout(150);
  check("Ctrl+Z elsewhere undoes it", (await keys()).includes("home.router.ip") && (await bar.count()) === 0);

  await remove();
  // Something else saved (here or from the popup): the vault drops the undo.
  await page.evaluate(() => { window.__undo = null; window.__emit("vault-changed", null); });
  await page.waitForTimeout(100);
  check("the bar goes once anything else is saved", (await bar.count()) === 0);

  // The automatic delete of expired items (Settings, Security) can be undone the same way.
  await page.evaluate(() => {
    window.__keys = [];
    window.__undo = { keys: ["home.router.ip", "home.wifi.name"], expired: true };
    window.__emit("vault-changed", null);
  });
  await bar.waitFor();
  check("the bar counts the expired items deleted automatically",
    (await bar.innerText()).includes("Deleted 2 expired items, starting with home.router.ip."));
  await bar.getByRole("button", { name: "Undo" }).click();
  await page.waitForTimeout(150);
  const back = await keys();
  check("Undo brings all of them back", back.includes("home.router.ip") && back.includes("home.wifi.name") && (await bar.count()) === 0);

  await page.evaluate(() => {
    window.__keys = ["home.router.ip"];
    window.__undo = { keys: ["home.wifi.name"], expired: true };
    window.__emit("vault-changed", null);
  });
  await bar.waitFor();
  check("one expired item is named", (await bar.innerText()).includes("Deleted the expired item home.wifi.name."));

  await browser.close();
  process.exit(failed ? 1 : 0);
})();
