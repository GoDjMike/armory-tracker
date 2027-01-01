import React, { useEffect, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Delete,
  KeyRound,
  Loader2,
  Lock,
  QrCode,
  Shield,
  ShieldCheck,
  ShieldOff,
  XCircle,
} from "lucide-react";
import type { MobilePinUnlockResponse, UserDto } from "../types/models";
import { isWebCryptoAvailable } from "./e2eCrypto";
import { mobileApi, SessionExpiredError, type MobileSessionContext } from "./mobileApi";
import { getOrCreateDeviceIdentity, type MobileAuthCache } from "./offlineDb";

export type PairingEndReason = "none" | "wiped" | "expired_with_queue" | "locked_out";

interface MobilePairingFlowProps {
  launchSlug: string | null;
  launchPairingToken: string | null;
  launchE2eKeyB64: string | null;
  existingAuth: MobileAuthCache | null;
  pendingQueueCount: number;
  endReason: PairingEndReason;
  onSessionReady: (auth: MobileAuthCache, idleSeconds?: number) => Promise<void>;
}

function detectFriendlyDeviceName(): string {
  const { deviceName } = getOrCreateDeviceIdentity();
  const ua = navigator.userAgent || "";
  let browser = "Browser";
  if (/Edg/i.test(ua)) browser = "Edge";
  else if (/CriOS|Chrome/i.test(ua)) browser = "Chrome";
  else if (/Safari/i.test(ua)) browser = "Safari";
  if (/iPad/i.test(ua)) return `iPad (${browser})`;
  if (/iPhone/i.test(ua)) return `iPhone (${browser})`;
  if (/Android/i.test(ua)) return `Android Tablet (${browser})`;
  return `${deviceName} (${browser})`;
}

export const MobilePairingFlow: React.FC<MobilePairingFlowProps> = ({
  launchSlug,
  launchPairingToken,
  launchE2eKeyB64,
  existingAuth,
  pendingQueueCount,
  endReason,
  onSessionReady,
}) => {
  const [phase, setPhase] = useState<
    "idle" | "requesting" | "waiting_approval" | "pin_unlock" | "rejected" | "error"
  >(() => {
    if (existingAuth && existingAuth.device_token && existingAuth.require_pin && !existingAuth.pin_unlocked) {
      return "pin_unlock";
    }
    if (launchSlug && launchPairingToken) {
      return "requesting";
    }
    return "idle";
  });

  const [pendingId, setPendingId] = useState<string | null>(null);
  const [verificationCode, setVerificationCode] = useState<string | null>(null);
  const [approvedAuth, setApprovedAuth] = useState<MobileAuthCache | null>(existingAuth);
  const [pin, setPin] = useState("");
  const requestRef = React.useRef<ReturnType<typeof mobileApi.requestPairing> | null>(null);
  const [pinBusy, setPinBusy] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const { deviceId } = getOrCreateDeviceIdentity();
  const friendlyDeviceName = detectFriendlyDeviceName();
  const canUseE2e = Boolean(launchE2eKeyB64 && isWebCryptoAvailable());

  // Step 1: Auto-submit QR pairing request on launch when ?pair=... is present
  useEffect(() => {
    if (phase !== "requesting" || !launchSlug || !launchPairingToken) return;
    let cancelled = false;

    (async () => {
      try {
        // A one-time token must survive Strict Mode effect replay without a second POST.
        requestRef.current ??= mobileApi.requestPairing(launchSlug, {
          pairing_token: launchPairingToken,
          device_id: deviceId,
          device_name: friendlyDeviceName,
        });
        const res = await requestRef.current;
        if (cancelled) return;
        setPendingId(res.pending_id);
        setVerificationCode(res.verification_code);
        setPhase("waiting_approval");
      } catch (err) {
        if (cancelled) return;
        setErrorMsg(
          err instanceof Error
            ? err.message
            : "This one-time QR code has expired or was already used. Generate a fresh 2-minute QR on your desktop."
        );
        setPhase("error");
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [phase, launchSlug, launchPairingToken, deviceId, friendlyDeviceName]);

  // Step 1b: Poll /s/<slug>/api/pair/status every 1.5s while awaiting Desktop Approval
  useEffect(() => {
    if (phase !== "waiting_approval" || !launchSlug || !pendingId) return;
    let active = true;

    let polling = false;
    let failures = 0;
    const poll = async () => {
      if (polling) return;
      polling = true;
      try {
        const st = await mobileApi.pollPairingStatus(launchSlug, pendingId, deviceId);
        if (!active) return;

        failures = 0;
        if (st.status === "approved" && st.device_token) {
          const authObj: MobileAuthCache = {
            slug: launchSlug,
            device_token: st.device_token,
            e2e_key_b64: canUseE2e ? launchE2eKeyB64 : null,
            use_e2e: canUseE2e,
            require_pin: Boolean(st.require_pin),
            pin_unlocked: !st.require_pin,
            wipe_cache_on_end: st.wipe_cache_on_end ?? true,
            host_user_name: st.host_user_name ?? null,
            user: null,
            saved_at: new Date().toISOString(),
          };
          setApprovedAuth(authObj);
          if (st.require_pin) {
            setPhase("pin_unlock");
          } else {
            await onSessionReady(authObj);
          }
        } else if (st.status === "rejected") {
          setPhase("rejected");
        } else if (st.status === "expired") {
          setErrorMsg("The pairing request timed out. Generate a fresh 2-minute QR on your desktop.");
          setPhase("error");
        }
      } catch (err) {
        if (!active) return;
        if (err instanceof SessionExpiredError) {
          setErrorMsg("The desktop mobile session was closed before approval.");
          setPhase("error");
        } else if (++failures >= 4) {
          setErrorMsg("Cannot reach the desktop. Check the network and scan a new code.");
          setPhase("error");
        }
      } finally {
        polling = false;
      }
    };

    const timer = window.setInterval(() => void poll(), 1500);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, [phase, launchSlug, pendingId, deviceId, canUseE2e, launchE2eKeyB64, onSessionReady]);

  // Step 2: Submit Quick PIN Unlock
  const handlePinSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!approvedAuth || pin.length < 4) return;
    setPinBusy(true);
    setErrorMsg(null);
    try {
      const ctx: MobileSessionContext = {
        slug: approvedAuth.slug,
        deviceToken: approvedAuth.device_token,
        e2eKeyB64: approvedAuth.e2e_key_b64,
        useE2e: approvedAuth.use_e2e,
      };
      const resp: MobilePinUnlockResponse = await mobileApi.pinUnlock(ctx, pin);
      if (resp.unlocked) {
        const unlockedAuth: MobileAuthCache = {
          ...approvedAuth,
          pin_unlocked: true,
          user: resp.user as UserDto,
          saved_at: new Date().toISOString(),
        };
        await onSessionReady(unlockedAuth, resp.session_expires_in_secs);
      } else {
        throw new Error("Incorrect Armory PIN.");
      }
    } catch (err) {
      setPin("");
      if (err instanceof SessionExpiredError) {
        setErrorMsg(
          "Session locked or ended (too many failed PIN attempts or closed on desktop). Start a new session on your desktop."
        );
        setPhase("error");
      } else {
        setErrorMsg(err instanceof Error ? err.message : "Could not verify the PIN.");
      }
    } finally {
      setPinBusy(false);
    }
  };

  return (
    <div className="flex min-h-screen flex-col items-center justify-center bg-surface-sidebar p-4 text-ink-sidebar-active">
      <div className="w-full max-w-md space-y-5">
        {/* Official Emblem */}
        <div className="text-center">
          <div className="mx-auto mb-3 flex h-16 w-16 items-center justify-center rounded-2xl bg-accent-fill text-accent-ink shadow-xl">
            <Shield className="h-9 w-9" />
          </div>
          <div className="text-[11px] font-semibold uppercase tracking-[0.12em] text-ink-sidebar-muted">
            Armory Tracker
          </div>
          <h1 className="mt-1 text-xl font-extrabold">Pair this device</h1>
          {window.location.protocol === "http:" && (
            <p className="mt-2 text-sm text-amber-200">
              This page uses unencrypted HTTP. Only continue on a trusted connection.
            </p>
          )}
          {canUseE2e && (
            <div className="mt-2 inline-flex items-center gap-1.5 rounded-full bg-emerald-500/20 px-3 py-1 text-xs font-bold text-emerald-300">
              <Lock className="h-3.5 w-3.5" />
              Session encryption available
            </div>
          )}
        </div>

        {/* Preserved Offline Queue Recovery Banner */}
        {pendingQueueCount > 0 && (
          <div className="rounded-2xl border-2 border-amber-400 bg-amber-50 p-4 text-slate-900 shadow-lg">
            <div className="flex items-start gap-2.5">
              <AlertTriangle className="mt-0.5 h-5 w-5 shrink-0 text-amber-700" />
              <div className="text-xs">
                <div className="text-sm font-extrabold text-amber-950">
                  {pendingQueueCount} Offline Vault Item{pendingQueueCount === 1 ? "" : "s"} Safely Saved!
                </div>
                <p className="mt-1 text-amber-900">
                  {endReason === "expired_with_queue"
                    ? "Your previous session expired while offline, but zero data was lost. Start a fresh session on your desktop and scan the new QR code — your saved items & photos will upload automatically with zero duplicates."
                    : "As soon as you finish pairing and unlock, your saved offline items will upload automatically with zero duplicates."}
                </p>
              </div>
            </div>
          </div>
        )}

        {/* Main Card */}
        <div className="overflow-hidden rounded-2xl bg-white p-6 text-slate-900 shadow-2xl">
          {/* Requesting Pairing */}
          {phase === "requesting" && (
            <div className="space-y-3 py-8 text-center">
              <Loader2 className="mx-auto h-10 w-10 animate-spin text-accent-text" />
              <div className="text-base font-extrabold text-accent-text">
                Verifying One-Time Signed QR...
              </div>
              <p className="text-xs text-slate-500">
                Connecting as <strong>{friendlyDeviceName}</strong>
              </p>
            </div>
          )}

          {/* Waiting for Visual 6-Digit SAS Approval on Desktop */}
          {phase === "waiting_approval" && verificationCode && (
            <div className="space-y-5 text-center">
              <div className="inline-flex items-center gap-2 rounded-full bg-amber-100 px-3 py-1 text-xs font-extrabold text-amber-900">
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
                Waiting for Desktop Approval...
              </div>

              <div>
                <h2 className="text-base font-extrabold text-slate-900">
                  Confirm This Code Matches Your Desktop Screen
                </h2>
                <p className="mt-1 text-xs text-slate-500">
                  Click <strong>Approve device</strong> on your Windows armory computer once you verify this 6-digit code matches:
                </p>
              </div>

              <div className="rounded-2xl border-2 border-accent-bar bg-accent-soft py-6">
                <div className="text-[11px] font-bold uppercase tracking-widest text-slate-500">
                  6-Digit Verification Code
                </div>
                <div className="mt-1 font-mono text-5xl font-black tracking-[0.2em] text-accent-text">
                  {verificationCode}
                </div>
              </div>

              <div className="text-[11px] text-slate-500">
                Device: <strong>{friendlyDeviceName}</strong>
              </div>
            </div>
          )}

          {/* Step 2: Quick PIN Unlock */}
          {phase === "pin_unlock" && approvedAuth && (
            <form onSubmit={handlePinSubmit} className="space-y-4">
              <div className="text-center">
                <div className="mx-auto mb-2 inline-flex items-center gap-1.5 rounded-full bg-emerald-100 px-3 py-1 text-xs font-extrabold text-emerald-800">
                  <CheckCircle2 className="h-3.5 w-3.5" />
                  Device approved
                </div>
                <h2 className="text-lg font-extrabold text-accent-text">
                  Enter Your Quick PIN
                </h2>
                {approvedAuth.host_user_name && (
                  <p className="text-xs text-slate-500">
                    Use the Quick PIN for <strong>{approvedAuth.host_user_name}</strong>. The matching digits on the desktop were only for pairing.
                  </p>
                )}
                <p className="mt-2 text-xs text-slate-500">
                  Forgot it? An administrator can reset it on the PC in Settings → Staff &amp; Roles → Edit. Keep this page open.
                </p>
              </div>

              {errorMsg && (
                <div className="rounded-xl border border-red-300 bg-red-50 p-3 text-xs font-bold text-red-800">
                  {errorMsg}
                </div>
              )}

              <input
                type="password"
                inputMode="numeric"
                maxLength={8}
                className="input-field py-3 text-center font-mono text-3xl tracking-[0.45em]"
                placeholder="••••••"
                value={pin}
                onChange={(e) => setPin(e.target.value.replace(/\D/g, ""))}
              />

              <div className="grid grid-cols-3 gap-2">
                {["1", "2", "3", "4", "5", "6", "7", "8", "9", "Clear", "0", "Back"].map((k) => (
                  <button
                    key={k}
                    type="button"
                    onClick={() => {
                      if (k === "Clear") setPin("");
                      else if (k === "Back") setPin((p) => p.slice(0, -1));
                      else if (pin.length < 8) setPin((p) => p + k);
                    }}
                    className="flex h-14 items-center justify-center rounded-xl border border-slate-200 bg-slate-50 text-lg font-extrabold text-slate-800 active:bg-slate-200"
                  >
                    {k === "Back" ? <Delete className="h-5 w-5" /> : k}
                  </button>
                ))}
              </div>

              <button
                type="submit"
                disabled={pinBusy || pin.length < 4}
                className="btn-primary w-full py-3.5 text-base"
              >
                {pinBusy ? (
                  <Loader2 className="h-5 w-5 animate-spin" />
                ) : (
                  <KeyRound className="h-5 w-5" />
                )}
                {pinBusy ? "Unlocking Vault..." : "Unlock Mobile Session"}
              </button>
            </form>
          )}

          {/* Rejected */}
          {phase === "rejected" && (
            <div className="space-y-3 py-6 text-center">
              <XCircle className="mx-auto h-12 w-12 text-red-600" />
              <h2 className="text-lg font-extrabold text-red-900">Pairing Request Rejected</h2>
              <p className="text-xs text-slate-600">
                The armory desktop administrator rejected this device pairing request.
              </p>
            </div>
          )}

          {/* Error */}
          {phase === "error" && (
            <div className="space-y-3 py-6 text-center">
              <AlertTriangle className="mx-auto h-12 w-12 text-amber-600" />
              <h2 className="text-lg font-extrabold text-slate-900">Could not pair device</h2>
              <p className="text-xs text-slate-600">{errorMsg}</p>
            </div>
          )}

          {/* Idle / Ended / Wiped State */}
          {phase === "idle" && (
            <div className="space-y-4 py-4 text-center">
              {endReason === "wiped" ? (
                <>
                  <div className="mx-auto flex h-14 w-14 items-center justify-center rounded-full bg-emerald-100 text-emerald-700">
                    <ShieldCheck className="h-8 w-8" />
                  </div>
                  <h2 className="text-lg font-extrabold text-accent-text">
                    Session Ended — Device Cache Wiped
                  </h2>
                  <p className="text-xs text-slate-600">
                    All cached armory inventory records and session tokens have been safely erased from this device.
                  </p>
                </>
              ) : endReason === "expired_with_queue" ? (
                <>
                  <div className="mx-auto flex h-14 w-14 items-center justify-center rounded-full bg-amber-100 text-amber-700">
                    <ShieldOff className="h-8 w-8" />
                  </div>
                  <h2 className="text-lg font-extrabold text-accent-text">
                    Ready to Re-Pair &amp; Upload
                  </h2>
                  <p className="text-xs text-slate-600">
                    Open <strong>Mobile &amp; sync</strong> on your desktop PC, click{" "}
                    <strong>Start session</strong>, and scan the new QR code with your iPad Camera app.
                  </p>
                </>
              ) : (
                <>
                  <div className="mx-auto flex h-14 w-14 items-center justify-center rounded-full bg-accent-soft text-accent-text">
                    <QrCode className="h-8 w-8" />
                  </div>
                  <h2 className="text-lg font-extrabold text-accent-text">
                    Scan One-Time QR on Desktop to Begin
                  </h2>
                  <p className="text-xs leading-relaxed text-slate-600">
                    For security, the Armory Tracker mobile page only connects via a live, time-boxed session started on your desktop computer. Open{" "}
                    <strong>Mobile &amp; sync</strong> on your PC and scan the 2-minute QR code with your camera.
                  </p>
                </>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
