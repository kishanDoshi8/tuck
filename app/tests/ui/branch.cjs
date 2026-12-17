// The branch overview in the management window, with the Tauri bridge stubbed. Fake values only.
const { chromium } = require("playwright");

const stub = (label) => {
  window.__args = [];
  const callbacks = {};
  let id = 0;
  const now = Date.now();
  const day = 24 * 3600_000;
  const tree = (key, kind, secret, expired) => ({ key, highlights: key.split(".").map(() => []), kind, secret, expired });
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label }, currentWebview: { windowLabel: label, label } },
    transformCallback: (cb) => { id += 1; callbacks[id] = cb; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      window.__args.push([cmd, args]);
      switch (cmd) {
        case "copy": return 30;
        case "status":
          return { state: "unlocked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J",
            notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: "search", showKeyTips: false, quickUnlock: false };
        case "plugin:event|listen": return args.handler;
        case "list_items":
          return { filters: [], items: [
            tree("acme.staging.api_url", "url", false, false),
            tree("acme.staging.password", "text", true, false),
            tree("acme.prod.token", "token", true, true),
            tree("home.router.ip", "ip", false, false),
          ] };
        case "branch_items":
          return [
            { key: "acme.prod.token", kind: "token", secret: true, expiresAt: now - day, expired: true, lastUsedAt: null, preview: null },
            { key: "acme.staging.api_url", kind: "url", secret: false, expiresAt: null, expired: false,
              lastUsedAt: now - 2 * day, preview: "https://staging.example.com/api" },
            { key: "acme.staging.password", kind: "text", secret: true, expiresAt: now + 5 * day, expired: false,
              lastUsedAt: now - 200 * day, preview: null },
          ];
        case "get_item":
          return { key: args.key, kind: "url", secret: false, expiresAt: null, expired: false, aliases: [], comment: null,
            createdAt: now, updatedAt: now, lastUsedAt: null, preview: "https://staging.example.com/api" };
        case "check_save": return { key: args.input || null, error: null, kind: "text", secret: false, expiry: null,
          expiryDate: null, aliases: [], existing: null, suggestions: [] };
        default: return null;
      }
    },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
};

let failed = 0;
const check = (name, ok) => { if (!ok) failed += 1; console.log(`${ok ? "PASS" : "FAIL"}  ${name}`); };

(async () => {
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 1000, height: 700 }, colorScheme: "dark" });
  await page.addInitScript(stub, "manage");
  page.on("pageerror", (e) => { if (!e.message.includes("unregisterListener")) { failed += 1; console.log("pageerror", e.message); } });
  await page.goto(process.argv[2]);
  await page.getByRole("treeitem").filter({ has: page.locator(".tree-name", { hasText: /^acme$/ }) }).waitFor();
  await page.getByRole("treeitem").filter({ has: page.locator(".tree-name", { hasText: /^acme$/ }) }).click();

  const list = page.getByRole("list", { name: "Items under acme" });
  await list.waitFor();
  const asked = await page.evaluate(() => window.__args.filter(([c]) => c === "branch_items").map(([, a]) => a.path));
  check("the overview asks for the selected branch", asked.includes("acme"));
  check("one row per item", (await list.locator("li").count()) === 3);
  const summary = await page.locator(".branch-summary").innerText();
  check("the summary counts items, secrets, expired, expiring and unused",
    summary === "3 items · 2 secret · 1 expired · 1 expires within 30 days · 2 not used in 90 days");
  const text = await list.innerText();
  check("keys are shown below the branch", text.includes("staging.api_url") && !text.includes("acme.staging"));
  check("a non-secret shows its preview", text.includes("https://staging.example.com/api"));
  check("secrets are masked", (await list.locator(".branch-preview.masked").count()) === 2);
  check("expired and expiring items say so", text.includes("expired") && /expires in 5 days/.test(text));
  check("the rename button counts the items", (await page.getByRole("button", { name: "Rename 3 items" }).count()) === 1);
  const renameHelp = () => page.locator(".rename-field + .field-help").innerText();
  check("no example until a new name is typed", !(await renameHelp()).includes("becomes"));
  await page.locator(".rename-field input").fill("acme-corp");
  check("the example renames a real key under the branch",
    (await renameHelp()).includes("acme.prod.token becomes acme-corp.prod.token"));
  await page.locator(".rename-field input").fill("acme");

  await list.locator("li").nth(2).getByRole("button", { name: "Copy" }).click();
  await page.waitForTimeout(50);
  const copies = await page.evaluate(() => window.__args.filter(([c]) => c === "copy").map(([, a]) => a));
  check("Copy copies that item in Rust, window kept open",
    copies.length === 1 && copies[0].key === "acme.staging.password" && copies[0].close === false);
  check("Copy says the clipboard clears", (await page.getByRole("status").innerText()).includes("clears in 30 s"));
  const copyButton = list.locator("li").nth(2).locator(".branch-copy");
  check("the clicked Copy button turns into Copied", (await copyButton.innerText()).trim() === "Copied"
    && (await copyButton.getAttribute("class")).includes("copied"));
  check("other rows still say Copy", (await list.locator(".branch-copy.copied").count()) === 1);
  await page.waitForTimeout(2200);
  check("Copied goes back to Copy", (await copyButton.innerText()).trim() === "Copy");

  await page.getByRole("button", { name: "+ Add item here" }).click();
  await page.waitForTimeout(100);
  const add = page.getByRole("region", { name: "Add items" }).getByLabel("Key", { exact: true });
  check("Add item here starts Quick add under the branch", (await add.inputValue()).startsWith("acme."));

  await page.getByRole("treeitem").filter({ has: page.locator(".tree-name", { hasText: /^acme$/ }) }).click();
  await list.waitFor();
  await list.getByRole("button", { name: "Open acme.staging.api_url" }).click();
  await page.waitForTimeout(100);
  const got = await page.evaluate(() => window.__args.filter(([c]) => c === "get_item").map(([, a]) => a.key));
  check("clicking a row opens the item", got.includes("acme.staging.api_url"));

  await browser.close();
  process.exit(failed ? 1 : 0);
})();
