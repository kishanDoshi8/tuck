// Settings: the fields of config.json. Hotkeys, the unlock preset and the
// key tips and the notes folder apply at once; the vault path applies after a
// restart.
import { useEffect, useState, type FormEvent, type KeyboardEvent } from "react";
import {
  changePassword,
  errorCode,
  errorText,
  getSettings,
  restartApp,
  setHotkey,
  setEnterPastes,
  setNotesFormatting,
  setReadSelection,
  setShowKeyTips,
  setStartWithWindows,
  openLogFolder,
  setUnlockPreset,
  setNotesPath,
  setVaultPath,
  suspendHotkeys,
  type Mode,
  type Settings,
  type UnlockPreset,
} from "../shared/api";

const PRESETS: { id: UnlockPreset; name: string; text: string }[] = [
  {
    id: "convenient",
    name: "Convenient",
    text: "Master password once per Windows sign-in, at least every 30 days. Never locks while you are signed in.",
  },
  {
    id: "balanced",
    name: "Balanced",
    text: "Master password once per Windows sign-in, at least every 14 days. Locks with Windows and on sleep; Windows Hello unlocks.",
  },
  {
    id: "strict",
    name: "Strict",
    text: "Master password every time. Locks with Windows, on sleep and after 10 minutes without using tuck.",
  },
];

export function SettingsPage() {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [error, setError] = useState("");

  const reload = () => getSettings().then(setSettings, (e) => setError(errorText(e)));
  useEffect(() => {
    void reload();
  }, []);

  if (!settings) {
    return <section className="details settings">{error && <p className="status-error">{error}</p>}</section>;
  }

  async function apply(action: () => Promise<void>) {
    setError("");
    try {
      await action();
    } catch (e) {
      setError(errorText(e));
    }
    await reload();
  }

  const restartNeeded = settings.vaultPath !== settings.runningVaultPath;

  return (
    <section className="details settings" aria-label="Settings">
      <div className="details-body">
        <h1 className="page-title">Settings</h1>
        {error && <p className="status-error">{error}</p>}
        {settings.warnings.map((warning) => (
          <p key={warning} className="status-error">
            {warning}
          </p>
        ))}

        <h2>Hotkeys</h2>
        <p className="field-help">Click a hotkey, then press the new combination. Esc cancels.</p>
        {settings.hotkeyError && <p className="status-error">{settings.hotkeyError}</p>}
        <div className="fields">
          <HotkeyField label="Search" mode="find" value={settings.hotkey} onSaved={reload} />
          <HotkeyField label="Save" mode="save" value={settings.saveHotkey} onSaved={reload} />
          <HotkeyField label="Notes" mode="notes" value={settings.notesHotkey} onSaved={reload} />
        </div>
        <p className="field-help hotkey-tip">
          Tip: a hotkey you can press with one hand is quicker, such as <code>Ctrl+`</code> (the
          key under Esc) or a function key. A hotkey works in every app, so it takes the
          combination away from apps that use it, like the terminal shortcut in code editors.
        </p>

        <h2>Unlock</h2>
        <div className="presets" role="radiogroup" aria-label="Unlock preset">
          {PRESETS.map((preset) => (
            <label
              key={preset.id}
              className={settings.unlockPreset === preset.id ? "preset on" : "preset"}
            >
              <input
                type="radio"
                name="preset"
                checked={settings.unlockPreset === preset.id}
                onChange={() => void apply(() => setUnlockPreset(preset.id))}
              />
              <span className="preset-name">{preset.name}</span>
              <span className="preset-text">{preset.text}</span>
            </label>
          ))}
        </div>
        {!settings.helloAvailable && (
          <p className="field-help">
            Windows Hello is not set up on this PC, so tuck asks for the master password instead.
          </p>
        )}

        <h2>Master password</h2>
        <PasswordForm />

        <h2>Startup</h2>
        <label className="field field-check">
          <span className="field-name">Start with Windows</span>
          <input
            type="checkbox"
            checked={settings.startWithWindows}
            onChange={(e) => {
              const enabled = e.target.checked;
              void apply(() => setStartWithWindows(enabled));
            }}
          />
          <span className="field-help">
            Run tuck in the tray when you sign in, so the hotkeys always work
          </span>
        </label>

        <h2>Popup</h2>
        <label className="field field-check">
          <span className="field-name">Key tips</span>
          <input
            type="checkbox"
            checked={settings.showKeyTips}
            onChange={(e) => {
              const show = e.target.checked;
              void apply(() => setShowKeyTips(show));
            }}
          />
          <span className="field-help">Show key tips in the save box</span>
        </label>
        <label className="field field-check">
          <span className="field-name">Selected text</span>
          <input
            type="checkbox"
            checked={settings.readSelection}
            onChange={(e) => {
              const on = e.target.checked;
              void apply(() => setReadSelection(on));
            }}
          />
          <span className="field-help">
            The save hotkey takes the text selected in the app you are in, so you
            don&apos;t have to copy it first
          </span>
        </label>
        <label className="field field-check">
          <span className="field-name">Enter pastes</span>
          <input
            type="checkbox"
            checked={settings.enterPastes}
            onChange={(e) => {
              const on = e.target.checked;
              void apply(() => setEnterPastes(on));
            }}
          />
          <span className="field-help">
            In Search, Enter pastes into the app you came from and Shift+Enter copies. Pasting also
            copies, so if the paste misses, Ctrl+V still has the value
          </span>
        </label>

        <h2>Vault file</h2>
        <PathField
          value={settings.vaultPath}
          button="Save path"
          onSave={(path) => apply(() => setVaultPath(path))}
        />
        {restartNeeded && (
          <p className="restart">
            tuck uses <code>{settings.runningVaultPath}</code> until it restarts.
            <button type="button" className="button" onClick={() => void apply(restartApp)}>
              Restart now
            </button>
          </p>
        )}

        <h2>Notes</h2>
        <label className="field field-check">
          <span className="field-name">Formatting</span>
          <input
            type="checkbox"
            checked={settings.notesFormatting}
            onChange={(e) => {
              const on = e.target.checked;
              void apply(() => setNotesFormatting(on));
            }}
          />
          <span className="field-help">
            Show headings, lists and checkboxes formatted as you type. The files stay plain Markdown.
          </span>
        </label>
        <p className="field-help">
          Notes are plain Markdown files here, not encrypted. A new folder is used at once; notes
          already written stay in the old one, so move them yourself if you want them listed.
        </p>
        <PathField
          value={settings.notesPath}
          button="Save folder"
          onSave={(path) => apply(() => setNotesPath(path))}
        />

        <h2>Troubleshooting</h2>
        <p className="field-help">
          tuck keeps a small log of errors for bug reports. It never contains values or key names.
        </p>
        <p>
          <button type="button" className="button" onClick={() => void apply(openLogFolder)}>
            Open log folder
          </button>
        </p>
      </div>
    </section>
  );
}

interface HotkeyProps {
  label: string;
  mode: Mode;
  value: string;
  onSaved: () => void;
}

/** Click, then press a combination. The global hotkeys are off meanwhile,
 * so pressing the current one reaches this field instead of the popup. */
function HotkeyField({ label, mode, value, onSaved }: HotkeyProps) {
  const [recording, setRecording] = useState(false);
  const [error, setError] = useState("");

  // Leaving the page mid-recording must not leave the hotkeys off. (Closing
  // the window is handled in Rust, when the window is destroyed.)
  useEffect(() => {
    if (!recording) return;
    return () => void suspendHotkeys(false);
  }, [recording]);

  function start() {
    setError("");
    setRecording(true);
    void suspendHotkeys(true);
  }

  function stop() {
    setRecording(false);
    void suspendHotkeys(false);
  }

  async function onKeyDown(event: KeyboardEvent<HTMLButtonElement>) {
    if (!recording) return;
    event.preventDefault();
    if (event.key === "Escape") {
      stop();
      return;
    }
    const combo = comboOf(event);
    if (!combo) return;
    if (!hasModifier(event) && !/^F\d+$/.test(event.code)) {
      // Shift+K alone would swallow every capital K typed anywhere in Windows.
      setError("Use Ctrl, Alt or Win with the key (Shift alone is not enough).");
      return;
    }
    // Registering needs the old hotkeys back first, so a failed change keeps them.
    setRecording(false);
    await suspendHotkeys(false);
    try {
      await setHotkey(mode, combo);
      onSaved();
    } catch (e) {
      setError(errorText(e));
    }
  }

  return (
    <div className="field">
      <span className="field-name">{label}</span>
      <button
        type="button"
        className={recording ? "hotkey recording" : "hotkey"}
        onClick={() => (recording ? stop() : start())}
        onKeyDown={(e) => void onKeyDown(e)}
        onBlur={() => recording && stop()}
      >
        {recording ? "Press a combination…" : value}
      </button>
      {error && <span className="field-help status-error">{error}</span>}
    </div>
  );
}

/** Whether a hotkey has a modifier that typing does not use: Shift is used
 * for capitals, so it does not count. */
function hasModifier(event: KeyboardEvent): boolean {
  return event.ctrlKey || event.altKey || event.metaKey;
}

/** `Ctrl+Alt+K` (or `F9`) from a key press, in the form config.json uses;
 * null while only modifiers are pressed. */
function comboOf(event: KeyboardEvent): string | null {
  const modifiers = [
    event.ctrlKey && "Ctrl",
    event.altKey && "Alt",
    event.shiftKey && "Shift",
    event.metaKey && "Super",
  ].filter(Boolean);
  const code = event.code;
  // A modifier on its own is not a hotkey yet. A key without one is passed
  // on, so onKeyDown can accept a function key alone and refuse the rest.
  if (/^(Control|Alt|Shift|Meta|OS)(Left|Right)?$/.test(code)) {
    return null;
  }
  const key = /^Key([A-Z])$/.exec(code)?.[1] ?? /^Digit(\d)$/.exec(code)?.[1] ?? code;
  return [...modifiers, key].join("+");
}

interface PathFieldProps {
  value: string;
  /** The save button's text. */
  button: string;
  onSave: (path: string) => Promise<void>;
}

function PathField({ value, button, onSave }: PathFieldProps) {
  const [text, setText] = useState(value);
  useEffect(() => setText(value), [value]);
  const changed = text.trim() !== value;
  return (
    <form
      className="field path-field"
      onSubmit={(e) => {
        e.preventDefault();
        if (changed) void onSave(text.trim());
      }}
    >
      <span className="field-name">Path</span>
      <input value={text} onChange={(e) => setText(e.target.value)} spellCheck={false} />
      <button type="submit" className="button" disabled={!changed}>
        {button}
      </button>
    </form>
  );
}

/** Changing the master password: the current one, then the new one twice. */
function PasswordForm() {
  const [current, setCurrent] = useState("");
  const [next, setNext] = useState("");
  const [repeat, setRepeat] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [done, setDone] = useState<string[] | null>(null);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setDone(null);
    if (!current || !next) {
      setError("Type the current password and a new one.");
      return;
    }
    if (next !== repeat) {
      setError("The new passwords do not match.");
      return;
    }
    if (next === current) {
      setError("The new password is the same as the current one.");
      return;
    }
    setError("");
    setBusy(true);
    try {
      const left = await changePassword(current, next);
      setCurrent("");
      setNext("");
      setRepeat("");
      setDone(left);
    } catch (e) {
      setError(errorCode(e) === "wrongPassword" ? "The current password is wrong." : errorText(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <form className="password-form" onSubmit={(e) => void submit(e)}>
      <p className="field-help">
        Write the new password down somewhere safe: like the current one, it cannot be recovered.
        Backups made with the current password are deleted.
      </p>
      <label className="field">
        <span className="field-name">Current</span>
        <input type="password" value={current} onChange={(e) => setCurrent(e.target.value)} autoComplete="off" />
      </label>
      <label className="field">
        <span className="field-name">New</span>
        <input type="password" value={next} onChange={(e) => setNext(e.target.value)} autoComplete="off" />
      </label>
      <label className="field">
        <span className="field-name">Repeat new</span>
        <input type="password" value={repeat} onChange={(e) => setRepeat(e.target.value)} autoComplete="off" />
      </label>
      <div className="field">
        <button type="submit" className="button" disabled={busy}>
          {busy ? "Changing…" : "Change password"}
        </button>
      </div>
      {error && <p className="status-error">{error}</p>}
      {done && done.length === 0 && <p className="password-done">Master password changed.</p>}
      {done && done.length > 0 && (
        <div className="status-error">
          <p>
            Master password changed, but these backups could not be deleted. They still open with the
            old password, so delete them yourself:
          </p>
          <ul>
            {done.map((path) => (
              <li key={path}>
                <code>{path}</code>
              </li>
            ))}
          </ul>
        </div>
      )}
    </form>
  );
}
