import { useEffect, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import { createVault, errorText, unlock, unlockWithHello } from "./api";
import { Hint } from "./Kbd";
import { LockIcon } from "./icons";

interface Props {
  mode: "create" | "unlock";
  vaultPath: string;
  hotkey: string;
  /** Windows Hello can unlock instead of the master password. */
  quickUnlock: boolean;
  /** Ask Windows Hello as soon as the view appears (the window just opened). */
  askHelloNow: boolean;
  onDone: () => void;
  /** Esc closes the popup; the management window closes like any window. */
  escCloses?: boolean;
  /** Changes when the form is shown again (the popup switched back to it). */
  focusKey?: number;
}

export function UnlockView({
  mode,
  vaultPath,
  hotkey,
  quickUnlock,
  askHelloNow,
  onDone,
  escCloses = true,
  focusKey,
}: Props) {
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [helloOpen, setHelloOpen] = useState(false);
  const passwordRef = useRef<HTMLInputElement>(null);
  const confirmRef = useRef<HTMLInputElement>(null);
  // Effects run twice in development (React strict mode); one prompt is enough.
  const helloAsked = useRef(false);
  const canUseHello = mode === "unlock" && quickUnlock;

  async function askHello() {
    if (helloOpen) return;
    setHelloOpen(true);
    setError("");
    try {
      if (await unlockWithHello()) {
        onDone();
        return;
      }
      setError("Windows Hello was canceled. Type the master password, or Ctrl+H to try again.");
    } catch (e) {
      setError(errorText(e));
    } finally {
      setHelloOpen(false);
      passwordRef.current?.focus();
    }
  }

  // When the popup opens locked, ask Windows Hello right away: it is the
  // quickest way in. After a manual lock, wait for Ctrl+H or the next opening.
  useEffect(() => {
    if (canUseHello && askHelloNow && !helloAsked.current) {
      helloAsked.current = true;
      void askHello();
    }
    // Once per popup opening: the form is re-created each time it opens.
  }, [canUseHello, askHelloNow]);

  useEffect(() => {
    if (focusKey !== undefined) passwordRef.current?.focus();
  }, [focusKey]);

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (mode === "create" && password !== confirm) {
      setError("The passwords do not match.");
      return;
    }
    setBusy(true);
    setError("");
    try {
      await (mode === "create" ? createVault(password) : unlock(password));
      setPassword("");
      setConfirm("");
      onDone();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  function onKeyDown(event: KeyboardEvent<HTMLFormElement>) {
    if (canUseHello && event.ctrlKey && event.key.toLowerCase() === "h") {
      event.preventDefault();
      void askHello();
    } else if (
      event.key === "Enter" &&
      !event.ctrlKey &&
      !event.altKey &&
      !event.shiftKey &&
      !event.nativeEvent.isComposing
    ) {
      // Enter is handled here, not left to the browser: a form submits on
      // Enter only if it has a submit button or a single text field, and the
      // create form has two fields and no button, so Enter did nothing there.
      event.preventDefault();
      if (mode === "create" && event.target === passwordRef.current && confirm === "") {
        confirmRef.current?.focus();
      } else {
        event.currentTarget.requestSubmit();
      }
    }
  }

  // While the vault opens (deriving the key takes a moment) or Windows Hello
  // is up, a spinner takes the lock's place and the title says what is
  // happening, so the wait is plain to see.
  const working = busy || helloOpen;
  const title = busy
    ? mode === "create"
      ? "Creating your vault…"
      : "Opening your vault…"
    : helloOpen
      ? "Waiting for Windows Hello…"
      : mode === "create"
        ? "Create a vault"
        : "Unlock tuck";
  const action = mode === "create" ? "Create" : "Unlock";

  return (
    <form className="palette unlock-view" onSubmit={submit} onKeyDown={onKeyDown}>
      <div className="search-bar">
        <LockIcon />
        <input
          ref={passwordRef}
          type="password"
          placeholder={mode === "create" ? "New master password" : "Master password"}
          autoFocus
          value={password}
          onChange={(e) => setPassword(e.target.value)}
          disabled={busy}
        />
      </div>
      {mode === "create" && (
        <div className="search-bar">
          <LockIcon />
          <input
            ref={confirmRef}
            type="password"
            placeholder="Repeat master password"
            value={confirm}
            onChange={(e) => setConfirm(e.target.value)}
            disabled={busy}
          />
        </div>
      )}
      <div className="form-body">
        <div className={working ? "lock-badge working" : "lock-badge"} aria-busy={working}>
          {working ? <span className="spinner" /> : <LockIcon />}
        </div>
        <h1 role="status">{title}</h1>
        <p className="path">{vaultPath}</p>
        {mode === "create" && (
          <p className="create-note">
            Write it down somewhere safe: a forgotten master password cannot be recovered.
          </p>
        )}
        {error && <p className="status status-error">{error}</p>}
      </div>
      <footer className="legend">
        <Hint keys={["↵"]} label={action} />
        {canUseHello && <Hint keys={["Ctrl", "H"]} label="Windows Hello" />}
        {escCloses && <Hint keys={["Esc"]} label="Close" />}
        <span className="legend-right">{hotkey} opens tuck</span>
      </footer>
    </form>
  );
}
