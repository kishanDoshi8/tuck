import { useState, type FormEvent } from "react";
import { createVault, errorText, unlock } from "./api";

interface Props {
  mode: "create" | "unlock";
  vaultPath: string;
  onDone: () => void;
}

export function PasswordForm({ mode, vaultPath, onDone }: Props) {
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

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

  const label = mode === "create" ? "Create" : "Unlock";

  return (
    <form className="password-form" onSubmit={submit}>
      <h1>{mode === "create" ? "Create a vault" : "Unlock"}</h1>
      <p className="path">{vaultPath}</p>
      <input
        type="password"
        placeholder="Master password"
        autoFocus
        value={password}
        onChange={(e) => setPassword(e.target.value)}
      />
      {mode === "create" && (
        <input
          type="password"
          placeholder="Repeat master password"
          value={confirm}
          onChange={(e) => setConfirm(e.target.value)}
        />
      )}
      <button type="submit" disabled={busy || password === ""}>
        {busy ? "Working…" : label}
      </button>
      {error && <p className="error">{error}</p>}
    </form>
  );
}
