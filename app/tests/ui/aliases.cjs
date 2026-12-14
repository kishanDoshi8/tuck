// `#name` in the save box adds an alias, with the Tauri bridge stubbed. The
// stub parses `#` roughly; the real parsing is tested in tuck-core. Fake values only.
const { chromium } = require("playwright");

const stub = () => {
  window.__saves = [];
  let id = 0;
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "popup" }, currentWebview: { windowLabel: "popup", label: "popup" } },
    transformCallback: () => { id += 1; return id; },
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      switch (cmd) {
        case "status":
          return { state: "unlocked", vaultPath: "C:\\fake\\vault-file", hotkey: "Ctrl+Alt+K", saveHotkey: "Ctrl+Alt+J",
            notesHotkey: "Ctrl+Alt+N", hotkeyError: null, warnings: [], mode: "save", showKeyTips: true, quickUnlock: false };
        case "plugin:event|listen": return args.handler;
        case "start_value": return { text: "fake-secret-123", source: "clipboard" };
        case "check_save": {
          const [key, ...aliases] = args.input.split("#").map((part) => part.trim());
          return { key: key || null, error: null, kind: "text", secret: true, expiry: null, expiryDate: null,
            aliases: aliases.filter(Boolean), existing: null, suggestions: [] };
        }
        case "save_item":
          window.__saves.push(args.input);
          return { key: args.input.split("#")[0].trim(), clipboardNote: null };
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
  await page.getByLabel("Key to save the value under").waitFor();
  await page.waitForTimeout(200);

  const tips = await page.locator(".tips").innerText();
  check("key tips show # with the sample key", tips.includes("#billing") && tips.includes("Add another name to find it by"));

  await page.keyboard.type("stripe.test.secret_key #billing #pay");
  await page.waitForTimeout(200);
  const badges = await page.locator(".chips .badge").allInnerTexts();
  check("each alias shows as a badge", badges.includes("#billing") && badges.includes("#pay"));
  if (shots) await page.screenshot({ path: `${shots}/save-aliases-dark.png` });

  await page.keyboard.press("Enter");
  await page.waitForTimeout(200);
  check("the aliases are saved with the key",
    (await page.evaluate(() => window.__saves)).join() === "stripe.test.secret_key #billing #pay");

  await browser.close();
  process.exit(failed ? 1 : 0);
})();
