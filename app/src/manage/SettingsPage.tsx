// Settings: the fields of config.json, grouped by what they change (hotkeys,
// Search, the save box, notes, security, the app). Everything applies at once
// except choosing another vault file, which applies after a restart.
import { useEffect, useState, type FormEvent, type KeyboardEvent, type ReactNode } from "react";
import {
  changePassword,
  errorCode,
  errorText,
  forgetSearchHistory,
  getSettings,
  clearTime,
  restartApp,
  setClipboardClear,
  setHotkey,
  setEnterPastes,
  setNotesFormatting,
  setReadSelection,
  setShowKeyTips,
  setStartWithWindows,
  setTheme,
  openLogFolder,
  setUnlockPreset,
  pickFolder,
  pickVaultFile,
  moveVault,
  expiredCount,
  setDeleteExpired,
  setNotesPath,
  setVaultPath,
  suspendHotkeys,
  type Mode,
  type Settings,
  type Theme,
  type UnlockPreset,
  type MovedVault,
} from "../shared/api";
import { AbbreviationsEditor } from "./AbbreviationsEditor";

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

const THEMES: { id: Theme; name: string }[] = [
  { id: "system", name: "Same as Windows" },
  { id: "light", name: "Light" },
  { id: "dark", name: "Dark" },
];

interface Props {
  /** Unsaved edits in the abbreviation table, for the window's guard. */
  onDirty: (dirty: boolean) => void;
}

export function SettingsPage({ onDirty }: Props) {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [error, setError] = useState("");
  // The abbreviation table opens in place of the page.
  const [editingAbbreviations, setEditingAbbreviations] = useState(false);

  const reload = () => getSettings().then(setSettings, (e) => setError(errorText(e)));
  useEffect(() => {
    void reload();
  }, []);

  if (editingAbbreviations) {
    return <AbbreviationsEditor onClose={() => setEditingAbbreviations(false)} onDirty={onDirty} />;
  }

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
        <p className="lead">Changes apply at once, except a new vault file, which needs a restart.</p>
        {error && <p className="status-error">{error}</p>}
        {settings.warnings.map((warning) => (
          <p key={warning} className="status-error">
            {warning}
          </p>
        ))}

        <SettingsSection
          title="Hotkeys"
          description="They work in every app. Click one, then press the new combination; Esc cancels."
        >
          {settings.hotkeyError && <p className="setting-alert status-error">{settings.hotkeyError}</p>}
          <HotkeyField
            label="Search"
            help="Find an item and copy or paste it"
            mode="find"
            value={settings.hotkey}
            onSaved={reload}
          />
          <HotkeyField
            label="Save"
            help="Save the selected or copied text under a key"
            mode="save"
            value={settings.saveHotkey}
            onSaved={reload}
          />
          <HotkeyField
            label="Notes"
            help="Open the note you edited last"
            mode="notes"
            value={settings.notesHotkey}
            onSaved={reload}
          />
        </SettingsSection>
        <p className="settings-tip">
          Tip: a hotkey you can press with one hand is quicker, such as <code>Ctrl+`</code> (the key
          under Esc) or a function key. A hotkey takes its combination away from every other app,
          such as the terminal shortcut in code editors.
        </p>

        <SettingsSection title="Search">
          <Toggle
            label="Enter pastes"
            checked={settings.enterPastes}
            onChange={(on) => void apply(() => setEnterPastes(on))}
          >
            Enter pastes into the app you came from and Shift+Enter copies. Off: the other way
            round. Pasting also copies, so if a paste misses, Ctrl+V still works.
          </Toggle>
          <SettingRow
            label="Abbreviations"
            help={
              <>
                Short forms search understands, like <code>pw</code> for password. Add your own,
                such as <code>stg</code> for staging.
              </>
            }
            control={
              <button type="button" className="button" onClick={() => setEditingAbbreviations(true)}>
                Edit…
              </button>
            }
          />
          <SearchHistoryRow />
        </SettingsSection>

        <SettingsSection title="Save box">
          <Toggle
            label="Use selected text"
            checked={settings.readSelection}
            onChange={(on) => void apply(() => setReadSelection(on))}
          >
            The save hotkey takes the text selected in the app you are in, so you don&apos;t have to
            copy it first. Off: it always takes the clipboard.
          </Toggle>
          <Toggle
            label="Key tips"
            checked={settings.showKeyTips}
            onChange={(on) => void apply(() => setShowKeyTips(on))}
          >
            Explain keys and modifiers, such as <code>*</code> for a secret, while you type a key.
          </Toggle>
        </SettingsSection>

        <SettingsSection
          title="Notes"
          description="Notes are plain Markdown files, not encrypted. Keep secrets in the vault."
        >
          <Toggle
            label="Formatting"
            checked={settings.notesFormatting}
            onChange={(on) => void apply(() => setNotesFormatting(on))}
          >
            Hide the Markdown marks and show headings, lists and checkboxes formatted. The files stay
            plain Markdown.
          </Toggle>
          <SettingRow
            label="Notes folder"
            help="A new folder is used at once. Notes already written stay in the old one; move them yourself to keep them listed."
          >
            <PathField
              label="Notes folder"
              value={settings.notesPath}
              onSave={(path) => apply(() => setNotesPath(path))}
              onChoose={() =>
                apply(async () => {
                  const folder = await pickFolder("notes");
                  if (folder) await setNotesPath(folder);
                })
              }
            />
          </SettingRow>
        </SettingsSection>

        <SettingsSection
          title="Security"
          description="Choose when tuck asks for the master password and when it locks."
        >
          <div className="presets" role="radiogroup" aria-label="Unlock preset">
            {PRESETS.map((preset) => (
              <label key={preset.id} className={settings.unlockPreset === preset.id ? "preset on" : "preset"}>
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
            {!settings.helloAvailable && (
              <p className="setting-note">
                Windows Hello is not set up on this PC, so tuck asks for the master password instead.
              </p>
            )}
          </div>
          {settings.clipboardClearSeconds !== null && (
            <SettingRow
              label="Clear the clipboard after"
              help="A value you copy or paste is removed from the clipboard after this long, unless you copied something else meanwhile. Kept in the vault."
              control={
                <select
                  aria-label="Clear the clipboard after"
                  value={settings.clipboardClearSeconds}
                  onChange={(e) => void apply(() => setClipboardClear(Number(e.target.value)))}
                >
                  {settings.clipboardClearChoices.map((seconds) => (
                    <option key={seconds} value={seconds}>
                      {clearTime(seconds)}
                    </option>
                  ))}
                </select>
              }
            />
          )}
          {settings.clipboardClearSeconds !== null && (
            <DeleteExpiredRow
              days={settings.deleteExpiredDays}
              choices={settings.deleteExpiredChoices}
              onChanged={() => void reload()}
            />
          )}
          <PasswordRow />
        </SettingsSection>

        <SettingsSection title="App">
          <SettingRow
            label="Theme"
            help="Light or dark, for every tuck window."
            control={
              <select
                aria-label="Theme"
                value={settings.theme}
                onChange={(e) => void apply(() => setTheme(e.target.value as Theme))}
              >
                {THEMES.map((theme) => (
                  <option key={theme.id} value={theme.id}>
                    {theme.name}
                  </option>
                ))}
              </select>
            }
          />
          <Toggle
            label="Start with Windows"
            checked={settings.startWithWindows}
            onChange={(on) => void apply(() => setStartWithWindows(on))}
          >
            Run tuck in the tray when you sign in, so the hotkeys always work.
          </Toggle>
          <SettingRow
            label="Vault file"
            help="The encrypted file that holds your items. Another file is used after a restart; a moved vault at once."
          >
            <PathField
              label="Vault file"
              value={settings.vaultPath}
              onSave={(path) => apply(() => setVaultPath(path))}
              onChoose={() =>
                apply(async () => {
                  const file = await pickVaultFile();
                  if (file) await setVaultPath(file);
                })
              }
            />
            <MoveVault blocked={restartNeeded} onMoved={() => void reload()} />
            {restartNeeded && (
              <p className="restart">
                tuck uses <code>{settings.runningVaultPath}</code> until it restarts.
                <button type="button" className="button" onClick={() => void apply(restartApp)}>
                  Restart now
                </button>
              </p>
            )}
          </SettingRow>
          <SettingRow
            label="Error log"
            help="A small log of errors, for bug reports. It never contains values or key names."
            control={
              <button type="button" className="button" onClick={() => void apply(openLogFolder)}>
                Open log folder
              </button>
            }
          />
        </SettingsSection>
      </div>
    </section>
  );
}

/** A titled group of settings rows. */
function SettingsSection({
  title,
  description,
  children,
}: {
  title: string;
  description?: string;
  children: ReactNode;
}) {
  const id = `settings-${title.toLowerCase().replace(/\W+/g, "-")}`;
  return (
    <section className="settings-section" aria-labelledby={id}>
      <h2 id={id}>{title}</h2>
      {description && <p className="settings-description">{description}</p>}
      <div className="settings-card">{children}</div>
    </section>
  );
}

interface RowProps {
  label: string;
  help?: ReactNode;
  /** Shown at the right of the name, such as a button. */
  control?: ReactNode;
  /** Shown under the name, full width, such as a path box. */
  children?: ReactNode;
}

/** One setting: its name and what it does, with the control at the right or below. */
function SettingRow({ label, help, control, children }: RowProps) {
  return (
    <div className="setting">
      <div className="setting-text">
        <span className="setting-name">{label}</span>
        {help && <span className="setting-help">{help}</span>}
      </div>
      {control && <div className="setting-control">{control}</div>}
      {children && <div className="setting-extra">{children}</div>}
    </div>
  );
}

/** An on/off setting: the whole row is the label, so clicking the text toggles it. */
function Toggle({
  label,
  checked,
  onChange,
  children,
}: {
  label: string;
  checked: boolean;
  onChange: (on: boolean) => void;
  children: ReactNode;
}) {
  return (
    <label className="setting setting-toggle">
      <span className="setting-text">
        <span className="setting-name">{label}</span>
        <span className="setting-help">{children}</span>
      </span>
      <span className="setting-control">
        <input
          type="checkbox"
          role="switch"
          className="switch"
          checked={checked}
          onChange={(e) => onChange(e.target.checked)}
        />
      </span>
    </label>
  );
}

interface HotkeyProps {
  label: string;
  help: string;
  mode: Mode;
  value: string;
  onSaved: () => void;
}

/** Click, then press a combination. The global hotkeys are off meanwhile,
 * so pressing the current one reaches this field instead of the popup. */
function HotkeyField({ label, help, mode, value, onSaved }: HotkeyProps) {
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
    <SettingRow
      label={label}
      help={error ? <span className="status-error">{error}</span> : help}
      control={
        <button
          type="button"
          aria-label={`${label} hotkey`}
          className={recording ? "hotkey recording" : "hotkey"}
          onClick={() => (recording ? stop() : start())}
          onKeyDown={(e) => void onKeyDown(e)}
          onBlur={() => recording && stop()}
        >
          {recording ? "Press a combination…" : value}
        </button>
      }
    />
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
  /** For screen readers: what the path is of. */
  label: string;
  value: string;
  onSave: (path: string) => Promise<void>;
  /** Opens the Windows dialog and saves what was picked. */
  onChoose: () => Promise<void>;
}

/** A path to type or paste, or to pick with Choose…. */
function PathField({ label, value, onSave, onChoose }: PathFieldProps) {
  const [text, setText] = useState(value);
  useEffect(() => setText(value), [value]);
  const changed = text.trim() !== value;
  return (
    <form
      className="path-field"
      onSubmit={(e) => {
        e.preventDefault();
        if (changed) void onSave(text.trim());
      }}
    >
      <input
        aria-label={label}
        value={text}
        onChange={(e) => setText(e.target.value)}
        spellCheck={false}
      />
      <button type="submit" className="button" disabled={!changed}>
        Save
      </button>
      <button type="button" className="button" aria-label={`Choose the ${label.toLowerCase()}`} onClick={() => void onChoose()}>
        Choose…
      </button>
    </form>
  );
}

interface MoveVaultProps {
  /** Another vault is chosen for the next start: moving would mix them up. */
  blocked: boolean;
  onMoved: () => void;
}

/**
 * Moves the vault and its backups to a folder picked in the Windows dialog,
 * after a confirmation that names the folder.
 */
function MoveVault({ blocked, onMoved }: MoveVaultProps) {
  const [folder, setFolder] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [moved, setMoved] = useState<MovedVault | null>(null);

  async function pick() {
    setError("");
    setMoved(null);
    try {
      setFolder(await pickFolder("moveVault"));
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function move(target: string) {
    setError("");
    setBusy(true);
    try {
      setMoved(await moveVault(target));
      setFolder(null);
      onMoved();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="move-vault">
      {folder === null ? (
        <p className="move-vault-row">
          <button type="button" className="button" disabled={blocked} onClick={() => void pick()}>
            Move…
          </button>
          <span>
            {blocked
              ? "Restart first: another vault file is chosen."
              : "Move the vault and its backups to another folder, such as a synced one."}
          </span>
        </p>
      ) : (
        <p className="move-vault-row">
          <span>
            Move the vault and its backups to <code>{folder}</code>?
          </span>
          <button type="button" className="button button-primary" disabled={busy} onClick={() => void move(folder)}>
            {busy ? "Moving…" : "Move"}
          </button>
          <button type="button" className="button" disabled={busy} onClick={() => setFolder(null)}>
            Cancel
          </button>
        </p>
      )}
      {error && <p className="status-error">{error}</p>}
      {moved && moved.left.length === 0 && (
        <p className="move-vault-done">
          Moved to <code>{moved.path}</code>.
        </p>
      )}
      {moved && moved.left.length > 0 && (
        <div className="status-error">
          <p>
            Moved to <code>{moved.path}</code>, but these old files could not be deleted. They are
            copies of your vault, so delete them yourself:
          </p>
          <ul>
            {moved.left.map((path) => (
              <li key={path}>
                <code>{path}</code>
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}

interface DeleteExpiredProps {
  /** Days after expiry, or null when off. */
  days: number | null;
  choices: number[];
  onChanged: () => void;
}

const dayText = (days: number) => (days === 1 ? "1 day" : `${days} days`);

/**
 * Deleting expired items automatically: a switch and the days after expiry.
 * Turning it on, or choosing fewer days, first says how many items that
 * deletes at once, and waits for a confirmation when there are any.
 */
function DeleteExpiredRow({ days, choices, onChanged }: DeleteExpiredProps) {
  // A choice waiting for confirmation, and how many items it deletes now.
  const [pending, setPending] = useState<{ days: number; count: number } | null>(null);
  const [error, setError] = useState("");
  const [deleted, setDeleted] = useState<number | null>(null);

  async function apply(next: number | null) {
    setError("");
    try {
      setDeleted(await setDeleteExpired(next));
      setPending(null);
      onChanged();
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function choose(next: number) {
    setError("");
    setDeleted(null);
    try {
      const count = await expiredCount(next);
      if (count === 0) await apply(next);
      else setPending({ days: next, count });
    } catch (e) {
      setError(errorText(e));
    }
  }

  const on = pending !== null || days !== null;
  const shown = pending?.days ?? days ?? 7;
  return (
    <SettingRow
      label="Delete expired items"
      help={
        error ? (
          <span className="status-error">{error}</span>
        ) : (
          "Deletes an item this long after it expires, when tuck is unlocked. Includes tokens that expire on their own. Expired items stay listed until then."
        )
      }
      control={
        <span className="delete-expired-control">
          {on && (
            <select
              aria-label="Days after expiry"
              value={shown}
              onChange={(e) => void choose(Number(e.target.value))}
            >
              {choices.map((choice) => (
                <option key={choice} value={choice}>
                  {dayText(choice)} after
                </option>
              ))}
            </select>
          )}
          <input
            type="checkbox"
            role="switch"
            className="switch"
            aria-label="Delete expired items"
            checked={on}
            onChange={(e) => {
              setDeleted(null);
              if (e.target.checked) void choose(shown);
              else if (pending !== null && days === null) setPending(null);
              else void apply(null);
            }}
          />
        </span>
      }
    >
      {pending && (
        <p className="delete-expired-confirm">
          <span>
            {pending.count === 1 ? "1 item" : `${pending.count} items`} expired more than{" "}
            {dayText(pending.days)} ago and will be deleted now. Undo stays in the window until the next change.
          </span>
          <button type="button" className="button button-primary" onClick={() => void apply(pending.days)}>
            Delete and turn on
          </button>
          <button type="button" className="button" onClick={() => setPending(null)}>
            Cancel
          </button>
        </p>
      )}
      {deleted !== null && deleted > 0 && (
        <p className="delete-expired-done">
          Deleted {deleted === 1 ? "1 expired item" : `${deleted} expired items`}.
        </p>
      )}
    </SettingRow>
  );
}

/** Search learns from picks; this forgets them all. */
function SearchHistoryRow() {
  const [state, setState] = useState<"idle" | "busy" | "done">("idle");
  const [error, setError] = useState("");

  async function forget() {
    setError("");
    setState("busy");
    try {
      await forgetSearchHistory();
      setState("done");
    } catch (e) {
      setError(errorText(e));
      setState("idle");
    }
  }

  return (
    <SettingRow
      label="Search history"
      help={
        error ? (
          <span className="status-error">{error}</span>
        ) : state === "done" ? (
          "Forgotten. Search starts learning again from your next pick."
        ) : (
          "Search remembers which item you pick for what you type and puts it first next time. Kept encrypted in the vault."
        )
      }
      control={
        <button
          type="button"
          className="button"
          disabled={state !== "idle"}
          onClick={() => void forget()}
        >
          {state === "busy" ? "Forgetting…" : "Forget"}
        </button>
      }
    />
  );
}

/** The master password row: a button opens the form to change it. */
function PasswordRow() {
  const [open, setOpen] = useState(false);
  return (
    <SettingRow
      label="Master password"
      help="It cannot be recovered, so write a new one down somewhere safe. Changing it deletes the backups made with the old one."
      control={
        <button type="button" className="button" aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? "Cancel" : "Change…"}
        </button>
      }
    >
      {open && <PasswordForm />}
    </SettingRow>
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
      <label className="field">
        <span className="field-name">Current</span>
        <input autoFocus type="password" value={current} onChange={(e) => setCurrent(e.target.value)} autoComplete="off" />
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
