import React, { useState } from "react";
import {
  Cloud,
  Delete,
  KeyRound,
  Loader2,
  Lock,
  Moon,
  Shield,
  Sun,
  UserCheck,
} from "lucide-react";
import { useApp } from "../../context/AppContext";
import { api, extractErrorMessage } from "../../lib/api";

export const LoginScreen: React.FC = () => {
  const { systemStatus, handleLoginSuccess, theme, toggleTheme } = useApp();
  const [tab, setTab] = useState<"password" | "pin">("password");
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [pin, setPin] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const entraEnabled =
    systemStatus?.auth_mode === "entra" || systemStatus?.auth_mode === "hybrid";

  const handlePasswordSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!username.trim() || !password) {
      setError("Enter both your username and password to sign in.");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const user = await api.loginLocal(username.trim(), password);
      await handleLoginSuccess(user);
    } catch (err) {
      setError(extractErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handlePinSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!username.trim() || pin.length < 4) {
      setError("Enter your username and a 4 to 8 digit Quick PIN.");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const user = await api.loginPin(username.trim(), pin);
      await handleLoginSuccess(user);
    } catch (err) {
      setError(extractErrorMessage(err));
      setPin("");
    } finally {
      setBusy(false);
    }
  };

  const handleEntraLogin = async () => {
    setBusy(true);
    setError(null);
    try {
      const user = await api.startEntraLogin();
      await handleLoginSuccess(user);
    } catch (err) {
      setError(extractErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="relative flex min-h-screen flex-col items-center justify-center bg-surface-canvas p-5 text-ink-primary">
      <button
        type="button"
        onClick={toggleTheme}
        className="btn-secondary btn-sm absolute right-6 top-6"
        title="Switch light or dark theme"
      >
        {theme === "light" ? <Moon className="h-4 w-4" /> : <Sun className="h-4 w-4" />}
        {theme === "light" ? "Dark" : "Light"}
      </button>

      <div className="w-full max-w-md">
        {/* Emblem */}
        <div className="mb-5 text-center">
          <div className="squircle-outer mx-auto mb-3 flex h-12 w-12 items-center justify-center border border-line-sidebar bg-surface-sidebar text-[#97B89A] shadow-sm">
            <Shield className="h-6 w-6" />
          </div>
          <div className="kicker">Armory Tracker</div>
          <h1 className="mt-1 text-2xl font-semibold tracking-tight text-ink-primary">
            {systemStatus?.agency_name || "Armory Tracker"}
          </h1>
          <p className="mt-1 text-xs text-ink-muted">
            Workstation{" "}
            <span className="font-mono font-semibold text-ink-secondary">
              {systemStatus?.workstation_id}
            </span>
          </p>
        </div>

        {/* Sign-in Card */}
        <div className="card overflow-hidden">
          {/* Tabs */}
          <div className="grid grid-cols-2 border-b border-line-subtle bg-surface-sunken">
            <button
              type="button"
              onClick={() => {
                setTab("password");
                setError(null);
              }}
              className={`flex items-center justify-center gap-2 py-3.5 text-sm font-semibold transition-colors ${
                tab === "password"
                  ? "border-b-2 border-accent-bar bg-surface-raised text-ink-primary"
                  : "text-ink-muted hover:text-ink-primary"
              }`}
            >
              <Lock className="h-4 w-4" />
              Password
            </button>
            <button
              type="button"
              onClick={() => {
                setTab("pin");
                setError(null);
              }}
              className={`flex items-center justify-center gap-2 py-3.5 text-sm font-semibold transition-colors ${
                tab === "pin"
                  ? "border-b-2 border-accent-bar bg-surface-raised text-ink-primary"
                  : "text-ink-muted hover:text-ink-primary"
              }`}
            >
              <KeyRound className="h-4 w-4" />
              Quick PIN
            </button>
          </div>

          <div className="p-6">
            {error && (
              <div
                role="alert"
                className="squircle-inner mb-4 border border-signal-danger-border bg-signal-danger-bg p-3 text-xs font-medium leading-relaxed text-signal-danger-text"
              >
                {error}
              </div>
            )}

            {tab === "password" ? (
              <form onSubmit={handlePasswordSubmit} className="space-y-4">
                <div>
                  <label className="field-label">Username</label>
                  <input
                    type="text"
                    autoFocus
                    autoComplete="username"
                    className="input-field"
                    placeholder="Local username"
                    value={username}
                    onChange={(e) => setUsername(e.target.value)}
                  />
                </div>
                <div>
                  <label className="field-label">Password</label>
                  <input
                    type="password"
                    autoComplete="current-password"
                    className="input-field"
                    placeholder="Enter password"
                    value={password}
                    onChange={(e) => setPassword(e.target.value)}
                  />
                </div>
                <button type="submit" disabled={busy} className="btn-primary w-full py-2.5">
                  {busy ? (
                    <Loader2 className="h-4 w-4 animate-spin" />
                  ) : (
                    <UserCheck className="h-4 w-4" />
                  )}
                  {busy ? "Signing in…" : "Sign in"}
                </button>
              </form>
            ) : (
              <form onSubmit={handlePinSubmit} className="space-y-3.5">
                <div>
                  <label className="field-label">Username</label>
                  <input
                    type="text"
                    autoComplete="username"
                    className="input-field"
                    placeholder="Enter username"
                    value={username}
                    onChange={(e) => setUsername(e.target.value)}
                  />
                </div>
                <div>
                  <label className="field-label">Armory Quick PIN</label>
                  <input
                    type="password"
                    inputMode="numeric"
                    maxLength={8}
                    className="input-field text-center font-mono text-xl tracking-[0.4em]"
                    placeholder="••••••"
                    value={pin}
                    onChange={(e) => setPin(e.target.value.replace(/\D/g, ""))}
                  />
                </div>
                {/* Tactile keypad for quick vault entry (Fitts' Law targets + scale(0.97)) */}
                <div className="grid grid-cols-3 gap-2">
                  {["1", "2", "3", "4", "5", "6", "7", "8", "9", "Clear", "0", "Back"].map(
                    (key) => (
                      <button
                        key={key}
                        type="button"
                        onClick={() => {
                          if (key === "Clear") setPin("");
                          else if (key === "Back") setPin((p) => p.slice(0, -1));
                          else if (pin.length < 8) setPin((p) => p + key);
                        }}
                        className="squircle-inner flex h-10 items-center justify-center border border-line-subtle bg-surface-sunken text-sm font-semibold text-ink-primary transition-all duration-100 hover:border-line-strong hover:bg-surface-hover active:scale-[0.96]"
                      >
                        {key === "Back" ? <Delete className="h-4 w-4" /> : key}
                      </button>
                    )
                  )}
                </div>
                <button type="submit" disabled={busy} className="btn-primary w-full py-2.5">
                  {busy ? (
                    <Loader2 className="h-4 w-4 animate-spin" />
                  ) : (
                    <KeyRound className="h-4 w-4" />
                  )}
                  {busy ? "Verifying PIN…" : "Unlock with Quick PIN"}
                </button>
              </form>
            )}

            {entraEnabled && (
              <div className="mt-5 border-t border-line-subtle pt-5">
                <button
                  type="button"
                  disabled={busy}
                  onClick={handleEntraLogin}
                  className="btn-secondary w-full py-2.5"
                >
                  <Cloud className="h-4 w-4 text-ink-secondary" />
                  Sign in with Microsoft Entra ID
                </button>
              </div>
            )}
          </div>
        </div>

        <p className="mt-4 text-center text-xs leading-relaxed text-ink-muted">
          Forgot your password? Use your Quick PIN with your username, or ask an administrator to reset it in Settings.
        </p>
      </div>
    </div>
  );
};
