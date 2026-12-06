import { useState, type FormEvent } from "react";
import { createVault, errorText, testWindowsHello, unlock } from "./api";
import { Hint, LockIcon } from "./Kbd";

interface Props {
  mode: "create" | "unlock";
  vaultPath: string;
  hotkey: string;
  onDone: () => void;
}

export function PasswordForm({ mode, vaultPath, hotkey, onDone }: Props) {
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [hello, setHello] = useState("");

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

  const title = mode === "create" ? "Create a vault" : "Unlock tuck";
  const action = mode === "create" ? "Create" : "Unlock";

  return (
    <form className="palette password-form" onSubmit={submit}>
      <div className="search-bar">
        <LockIcon />
        <input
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
            type="password"
            placeholder="Repeat master password"
            value={confirm}
            onChange={(e) => setConfirm(e.target.value)}
            disabled={busy}
          />
        </div>
      )}
      <div className="form-body">
        <div className="lock-badge">
          <LockIcon />
        </div>
        <h1>{title}</h1>
        <p className="path">{vaultPath}</p>
        {mode === "unlock" && (
          <button
            type="button"
            className="tips-hide"
            onClick={() => {
              setError("");
              testWindowsHello().then(setHello, (e) => setHello(errorText(e)));
            }}
          >
            Test Windows Hello (experiment)
          </button>
        )}
        {hello && <p className="status">{hello}</p>}
        {busy && <p className="status">Deriving key…</p>}
        {error && <p className="status status-error">{error}</p>}
      </div>
      <footer className="legend">
        <Hint keys={["↵"]} label={action} />
        <Hint keys={["Esc"]} label="Close" />
        <span className="legend-right">{hotkey} opens tuck</span>
      </footer>
    </form>
  );
}
