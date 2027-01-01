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
      setError("Please enter both your username and password.");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const user = await api.loginLocal(username.trim(), password);
      await handleLoginSuccess(user);
    } catch (err) {
      setError(extractErrorMessage(err).includes("Authentication required") ? "Check your username and password, or use your Quick PIN." : extractErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handlePinSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!username.trim() || pin.length < 4) {
      setError("Please enter your username and 4–8 digit Quick PIN.");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const user = await api.loginPin(username.trim(), pin);
      await handleLoginSuccess(user);
    } catch (err) {
      setError(extractErrorMessage(err).includes("Authentication required") ? "Check your username and Quick PIN." : extractErrorMessage(err));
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
    <div className="relative flex min-h-screen flex-col items-center justify-center bg-slate-50 p-5 dark:bg-slate-950">
      <button
        type="button"
        onClick={toggleTheme}
        className="btn-secondary btn-sm absolute right-6 top-6"
        title="Toggle light or dark appearance"
      >
        {theme === "light" ? <Moon className="h-4 w-4" /> : <Sun className="h-4 w-4" />}
        {theme === "light" ? "Dark Mode" : "Light Mode"}
      </button>

      <div className="w-full max-w-md">
        {/* Emblem */}
        <div className="mb-4 text-center">
          <div className="mx-auto mb-3 flex h-12 w-12 items-center justify-center rounded-2xl bg-mo-navy text-teal-200 shadow-sm">
            <Shield className="h-6 w-6" />
          </div>
          <div className="text-sm font-medium text-slate-600 dark:text-slate-400">
            Armory Tracker
          </div>
          <h1 className="mt-1 text-2xl font-semibold text-mo-navy dark:text-white">
            {systemStatus?.agency_name || "Armory Tracker"}
          </h1>
          <p className="mt-1 text-xs text-slate-500 dark:text-slate-400">
            Workstation ID: <span className="font-mono font-semibold">{systemStatus?.workstation_id}</span>
          </p>
        </div>

        {/* Sign-in Card */}
        <div className="card overflow-hidden shadow-sm">
          {/* Tabs */}
          <div className="grid grid-cols-2 border-b border-slate-200 bg-slate-50 dark:border-slate-800 dark:bg-slate-900/80">
            <button
              type="button"
              onClick={() => {
                setTab("password");
                setError(null);
              }}
              className={`flex items-center justify-center gap-2 py-3.5 text-sm font-semibold transition ${
                tab === "password"
                  ? "border-b-2 border-mo-navy bg-white text-mo-navy dark:border-mo-gold dark:bg-slate-900 dark:text-teal-300"
                  : "text-slate-500 hover:text-slate-800 dark:text-slate-400"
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
              className={`flex items-center justify-center gap-2 py-3.5 text-sm font-semibold transition ${
                tab === "pin"
                  ? "border-b-2 border-mo-navy bg-white text-mo-navy dark:border-mo-gold dark:bg-slate-900 dark:text-teal-300"
                  : "text-slate-500 hover:text-slate-800 dark:text-slate-400"
              }`}
            >
              <KeyRound className="h-4 w-4" />
              Quick PIN
            </button>
          </div>

          <div className="p-6">
            {error && (
              <div className="mb-4 rounded-lg border border-red-300 bg-red-50 p-3 text-xs font-semibold text-red-800 dark:border-red-800 dark:bg-red-950/60 dark:text-red-200">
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
                <button
                  type="submit"
                  disabled={busy}
                  className="btn-primary w-full py-3"
                >
                  {busy ? (
                    <Loader2 className="h-4 w-4 animate-spin" />
                  ) : (
                    <UserCheck className="h-4 w-4" />
                  )}
                  {busy ? "Signing In..." : "Sign In to Armory"}
                </button>
              </form>
            ) : (
              <form onSubmit={handlePinSubmit} className="space-y-3">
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
                {/* Tactile keypad for quick vault entry */}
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
                        className="flex h-9 items-center justify-center rounded-lg border border-slate-200 bg-slate-50 text-sm font-semibold text-slate-800 transition hover:bg-slate-200 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100 dark:hover:bg-slate-700"
                      >
                        {key === "Back" ? <Delete className="h-4 w-4" /> : key}
                      </button>
                    )
                  )}
                </div>
                <button
                  type="submit"
                  disabled={busy}
                  className="btn-primary w-full py-3"
                >
                  {busy ? (
                    <Loader2 className="h-4 w-4 animate-spin" />
                  ) : (
                    <KeyRound className="h-4 w-4" />
                  )}
                  {busy ? "Verifying PIN..." : "Unlock with Quick PIN"}
                </button>
              </form>
            )}

            {entraEnabled && (
              <div className="mt-5 border-t border-slate-200 pt-5 dark:border-slate-800">
                <button
                  type="button"
                  disabled={busy}
                  onClick={handleEntraLogin}
                  className="btn-secondary w-full py-3"
                >
                  <Cloud className="h-4 w-4 text-slate-600" />
                  Sign in with Microsoft Entra ID
                </button>
              </div>
            )}
          </div>
        </div>

        <p className="mt-4 text-center text-xs text-slate-500 dark:text-slate-400">
          Forgot your password? If you set a Quick PIN, use it with your username. An administrator can reset passwords in Settings.
        </p>
      </div>
    </div>
  );
};
