import React, { useState } from "react";
import {
  ArrowLeft,
  ArrowRight,
  Building2,
  CheckCircle2,
  Cloud,
  Database,
  FileSpreadsheet,
  KeyRound,
  Loader2,
  Shield,
  ShieldCheck,
  Sparkles,
  UserCheck,
} from "lucide-react";
import { useApp } from "../../context/AppContext";
import { api, extractErrorMessage, newClientOpId } from "../../lib/api";
import type { ImportResultDto, SiteDto } from "../../types/models";
import { SpreadsheetImportPanel } from "../common/SpreadsheetImportModal";

export const OnboardingWizard: React.FC = () => {
  const { refreshSystemStatus, refreshReferenceData, refreshNotifications, addToast } = useApp();

  const [step, setStep] = useState<1 | 2 | 3 | 4>(1);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // Step 1: Auth Mode & First Admin
  const [authMode, setAuthMode] = useState<"local" | "entra" | "hybrid">("local");
  const [firstName, setFirstName] = useState("");
  const [lastName, setLastName] = useState("");
  const [email, setEmail] = useState("");
  const [username, setUsername] = useState("admin");
  const [password, setPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [pin, setPin] = useState("");
  const [entraTenantId, setEntraTenantId] = useState("");
  const [entraClientId, setEntraClientId] = useState("");

  // Step 2: Agency & First Storage Site
  const [agencyName, setAgencyName] = useState("");
  const [siteName, setSiteName] = useState("Main storage");
  const [siteCode, setSiteCode] = useState("HQ");
  const [siteAddress, setSiteAddress] = useState("");
  const [tagPrefix, setTagPrefix] = useState("HQ");

  // Step 3: Starting Inventory
  const [dataChoice, setDataChoice] = useState<"sample" | "import" | "clean">("clean");
  const [initializedForImport, setInitializedForImport] = useState(false);
  const [createdSites, setCreatedSites] = useState<SiteDto[]>([]);
  const [importResult, setImportResult] = useState<ImportResultDto | null>(null);

  const validateStep1 = (): string | null => {
    if (!firstName.trim() || !lastName.trim()) return "Please enter the administrator's first and last name.";
    if (!username.trim()) return "Please choose a sign-in username.";
    if (password.length < 8) return "Please choose a password of at least 8 characters.";
    if (password !== confirmPassword) return "Passwords do not match.";
    if (pin.trim() && !/^\d{4,8}$/.test(pin.trim())) {
      return "Quick PIN must be 4 to 8 digits (numbers only).";
    }
    if ((authMode === "entra" || authMode === "hybrid") && (!entraTenantId.trim() || !entraClientId.trim())) {
      return "Please enter both your Microsoft Entra Tenant ID and Application Client ID, or choose 100% Offline Local Setup.";
    }
    return null;
  };

  const validateStep2 = (): string | null => {
    if (!agencyName.trim()) return "Please enter your Agency or Department Name.";
    if (!siteName.trim()) return "Please enter your first Storage Site Name.";
    if (!siteCode.trim()) return "Please enter a short Site Code (e.g. HQ, TROOP-F).";
    return null;
  };

  const initializeSystem = async (loadSampleData: boolean): Promise<boolean> => {
    setBusy(true);
    setError(null);
    try {
      await api.completeOnboarding({
        client_op_id: newClientOpId(),
        agency_name: agencyName.trim(),
        auth_mode: authMode,
        admin_first_name: firstName.trim(),
        admin_last_name: lastName.trim(),
        admin_email: email.trim() || null,
        admin_username: username.trim(),
        admin_password: password,
        admin_pin: pin.trim() || null,
        first_site_name: siteName.trim(),
        first_site_code: siteCode.trim().toUpperCase(),
        first_site_address: siteAddress.trim() || null,
        entra_config:
          authMode === "local"
            ? null
            : {
                tenant_id: entraTenantId.trim(),
                client_id: entraClientId.trim(),
                redirect_port: 53682,
                role_group_mappings_json: {},
                enabled: true,
              },
        load_sample_data: loadSampleData,
      });

      // Sign in automatically so user can import spreadsheets or launch straight to dashboard
      await api.loginLocal(username.trim(), password);
      const sitesList = await api.listSites();
      if (tagPrefix.trim() && sitesList[0] && sitesList[0].tag_prefix !== tagPrefix.trim()) {
        await api
          .updateSite({
            client_op_id: newClientOpId(),
            id: sitesList[0].id,
            row_version: sitesList[0].row_version,
            name: null,
            agency_division: null,
            address: null,
            tag_prefix: tagPrefix.trim().toUpperCase(),
            custom_asset_types_json: null,
            custom_fields_schema_json: null,
            active: null,
          })
          .catch(() => {});
      }
      const updatedSites = await api.listSites();
      setCreatedSites(updatedSites);
      setInitializedForImport(true);
      return true;
    } catch (err) {
      setError(extractErrorMessage(err));
      return false;
    } finally {
      setBusy(false);
    }
  };

  const handlePrepareImporter = async () => {
    setDataChoice("import");
    if (!initializedForImport) {
      await initializeSystem(false);
    }
  };

  const handleFinalizeStep3 = async () => {
    setError(null);
    if (initializedForImport) {
      if (dataChoice === "sample") {
        setBusy(true);
        try {
          await api.loadSampleData(newClientOpId());
        } catch (err) {
          setError(extractErrorMessage(err));
          setBusy(false);
          return;
        }
        setBusy(false);
      }
      setStep(4);
      return;
    }

    const ok = await initializeSystem(dataChoice === "sample");
    if (ok) {
      setStep(4);
    }
  };

  const handleLaunchDashboard = async () => {
    setBusy(true);
    try {
      await refreshSystemStatus();
      await Promise.all([refreshReferenceData(), refreshNotifications()]);
      addToast("success", "Armory Ready", `${agencyName} has been configured and secured.`);
    } finally {
      setBusy(false);
    }
  };

  const steps = [
    { num: 1, title: "Sign-In & Admin", icon: UserCheck },
    { num: 2, title: "Agency & Vault Site", icon: Building2 },
    { num: 3, title: "Inventory Setup", icon: FileSpreadsheet },
    { num: 4, title: "Ready to Launch", icon: CheckCircle2 },
  ];

  return (
    <div className="min-h-screen bg-gradient-to-br from-slate-100 via-slate-50 to-amber-50/40 px-4 py-8 dark:from-slate-950 dark:via-slate-900 dark:to-slate-950">
      <div className="mx-auto max-w-4xl">
        {/* App header */}
        <div className="mb-6 flex items-center gap-4">
          <div className="flex h-14 w-14 items-center justify-center rounded-2xl bg-mo-navy text-teal-700 dark:text-teal-300 shadow-lg">
            <Shield className="h-8 w-8" />
          </div>
          <div>
            <div className="text-xs font-semibold text-teal-700 dark:text-teal-300">
              First-Time Workstation Setup
            </div>
            <h1 className="text-2xl font-semibold text-mo-navy dark:text-white">
              Armory Tracker
            </h1>
            <p className="text-sm text-slate-600 dark:text-slate-400">
              Follow 4 simple steps to replace pen-and-paper logbooks with an audit-ready digital vault.
            </p>
          </div>
        </div>

        {/* Step Indicator */}
        <div className="mb-6 grid grid-cols-4 gap-2">
          {steps.map((s) => {
            const Icon = s.icon;
            const active = step === s.num;
            const done = step > s.num;
            return (
              <div
                key={s.num}
                className={`flex items-center gap-2.5 rounded-xl border px-3 py-2.5 transition ${
                  active
                    ? "border-mo-navy bg-mo-navy text-white shadow-sm dark:border-mo-gold dark:bg-mo-gold dark:text-slate-950"
                    : done
                    ? "border-emerald-300 bg-emerald-50 text-emerald-900 dark:border-emerald-800 dark:bg-emerald-950/40 dark:text-emerald-200"
                    : "border-slate-200 bg-white text-slate-500 dark:border-slate-800 dark:bg-slate-900"
                }`}
              >
                <Icon className="h-4 w-4 shrink-0" />
                <div className="min-w-0">
                  <div className="text-xs font-semibold opacity-75">Step {s.num}</div>
                  <div className="truncate text-xs font-semibold">{s.title}</div>
                </div>
              </div>
            );
          })}
        </div>

        {/* Card Container */}
        <div className="card overflow-hidden shadow-xl">
          <div className="p-6 md:p-8">
            {error && (
              <div className="mb-5 rounded-lg border border-red-300 bg-red-50 p-3.5 text-sm font-medium text-red-800 dark:border-red-800 dark:bg-red-950/50 dark:text-red-200">
                {error}
              </div>
            )}

            {/* STEP 1 */}
            {step === 1 && (
              <div className="space-y-6">
                <div>
                  <h2 className="text-lg font-semibold text-slate-900 dark:text-white">
                    1. Choose How Staff Sign In
                  </h2>
                  <p className="text-sm text-slate-600 dark:text-slate-400">
                    You can run 100% offline with local accounts &amp; fast PINs, or connect Microsoft Entra ID.
                  </p>
                </div>

                <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
                  {[
                    {
                      id: "local" as const,
                      title: "100% Offline Local Setup",
                      desc: "No internet needed. Local usernames, passwords, and Quick PINs.",
                      icon: KeyRound,
                    },
                    {
                      id: "hybrid" as const,
                      title: "Hybrid (Offline + Entra ID)",
                      desc: "Support Microsoft Entra ID SSO while keeping offline admin fallback.",
                      icon: ShieldCheck,
                    },
                    {
                      id: "entra" as const,
                      title: "Microsoft Entra ID Primary",
                      desc: "Use your organization’s Microsoft accounts with role group mapping.",
                      icon: Cloud,
                    },
                  ].map((m) => {
                    const Icon = m.icon;
                    const sel = authMode === m.id;
                    return (
                      <button
                        key={m.id}
                        type="button"
                        onClick={() => setAuthMode(m.id)}
                        className={`rounded-xl border-2 p-4 text-left transition ${
                          sel
                            ? "border-mo-navy bg-mo-navy/5 dark:border-mo-gold dark:bg-mo-gold/10"
                            : "border-slate-200 hover:border-slate-300 dark:border-slate-800"
                        }`}
                      >
                        <Icon className={`h-5 w-5 ${sel ? "text-mo-navy dark:text-teal-300" : "text-slate-400"}`} />
                        <div className="mt-2 text-sm font-semibold text-slate-900 dark:text-white">
                          {m.title}
                        </div>
                        <p className="mt-1 text-xs text-slate-600 dark:text-slate-400">{m.desc}</p>
                      </button>
                    );
                  })}
                </div>

                {(authMode === "entra" || authMode === "hybrid") && (
                  <div className="grid grid-cols-1 gap-4 rounded-xl border border-slate-200 bg-slate-50/60 p-4 dark:border-slate-900 dark:bg-slate-950/30 md:grid-cols-2">
                    <div>
                      <label className="field-label">Microsoft Entra Tenant ID *</label>
                      <input
                        type="text"
                        className="input-field font-mono text-xs"
                        placeholder="xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx"
                        value={entraTenantId}
                        onChange={(e) => setEntraTenantId(e.target.value)}
                      />
                    </div>
                    <div>
                      <label className="field-label">Application (Client) ID *</label>
                      <input
                        type="text"
                        className="input-field font-mono text-xs"
                        placeholder="xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx"
                        value={entraClientId}
                        onChange={(e) => setEntraClientId(e.target.value)}
                      />
                    </div>
                  </div>
                )}

                <div className="border-t border-slate-200 pt-5 dark:border-slate-800">
                  <h3 className="mb-3 text-sm font-semibold text-slate-900 dark:text-white">
                    Create First Armory Administrator Account
                  </h3>
                  <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
                    <div>
                      <label className="field-label">First Name *</label>
                      <input
                        type="text"
                        className="input-field"
                        placeholder="e.g. Alex"
                        value={firstName}
                        onChange={(e) => setFirstName(e.target.value)}
                      />
                    </div>
                    <div>
                      <label className="field-label">Last Name *</label>
                      <input
                        type="text"
                        className="input-field"
                        placeholder="e.g. Taylor"
                        value={lastName}
                        onChange={(e) => setLastName(e.target.value)}
                      />
                    </div>
                    <div>
                      <label className="field-label">Username *</label>
                      <input
                        type="text"
                        className="input-field"
                        placeholder="admin"
                        value={username}
                        onChange={(e) => setUsername(e.target.value)}
                      />
                    </div>
                    <div>
                      <label className="field-label">Work Email (Optional)</label>
                      <input
                        type="email"
                        className="input-field"
                        placeholder="admin@example.org"
                        value={email}
                        onChange={(e) => setEmail(e.target.value)}
                      />
                    </div>
                    <div>
                      <label className="field-label">Password (min 8 characters) *</label>
                      <input
                        type="password"
                        className="input-field"
                        value={password}
                        onChange={(e) => setPassword(e.target.value)}
                      />
                    </div>
                    <div>
                      <label className="field-label">Confirm Password *</label>
                      <input
                        type="password"
                        className="input-field"
                        value={confirmPassword}
                        onChange={(e) => setConfirmPassword(e.target.value)}
                      />
                    </div>
                    <div className="md:col-span-2">
                      <label className="field-label">
                        4–8 digit Quick PIN (Optional — for fast vault sign-in &amp; checkout sign-off)
                      </label>
                      <input
                        type="password"
                        inputMode="numeric"
                        maxLength={8}
                        className="input-field max-w-xs font-mono tracking-widest"
                        placeholder="e.g. 123456"
                        value={pin}
                        onChange={(e) => setPin(e.target.value.replace(/\D/g, ""))}
                      />
                    </div>
                  </div>
                </div>
              </div>
            )}

            {/* STEP 2 */}
            {step === 2 && (
              <div className="space-y-5">
                <div>
                  <h2 className="text-lg font-semibold text-slate-900 dark:text-white">
                    2. Configure Your Agency &amp; First Storage Vault
                  </h2>
                  <p className="text-sm text-slate-600 dark:text-slate-400">
                    This appears on official printed Custody Receipts, Transfer Manifests, and PDF Reports. You can add more storage sites anytime.
                  </p>
                </div>

                <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
                  <div className="md:col-span-2">
                    <label className="field-label">Agency / Department Name *</label>
                    <input
                      type="text"
                      className="input-field"
                      value={agencyName}
                      onChange={(e) => setAgencyName(e.target.value)}
                    />
                  </div>
                  <div>
                    <label className="field-label">Primary Storage Site / Armory Name *</label>
                    <input
                      type="text"
                      className="input-field"
                      value={siteName}
                      onChange={(e) => setSiteName(e.target.value)}
                    />
                  </div>
                  <div>
                    <label className="field-label">Short Site Code *</label>
                    <input
                      type="text"
                      className="input-field font-mono uppercase"
                      placeholder="HQ"
                      value={siteCode}
                      onChange={(e) => setSiteCode(e.target.value.toUpperCase())}
                    />
                  </div>
                  <div>
                    <label className="field-label">Asset Tag Prefix</label>
                    <input
                      type="text"
                      className="input-field font-mono uppercase"
                      placeholder="HQ"
                      value={tagPrefix}
                      onChange={(e) => setTagPrefix(e.target.value.toUpperCase())}
                    />
                    <p className="mt-1 text-xs text-slate-500">
                      New items automatically receive tags like <span className="font-mono font-semibold">{tagPrefix || siteCode}-0001</span>.
                    </p>
                  </div>
                  <div>
                    <label className="field-label">Physical Street Address (Optional)</label>
                    <input
                      type="text"
                      className="input-field"
                      value={siteAddress}
                      onChange={(e) => setSiteAddress(e.target.value)}
                    />
                  </div>
                </div>
              </div>
            )}

            {/* STEP 3 */}
            {step === 3 && (
              <div className="space-y-5">
                <div>
                  <h2 className="text-lg font-semibold text-slate-900 dark:text-white">
                    3. Load Your Starting Inventory
                  </h2>
                  <p className="text-sm text-slate-600 dark:text-slate-400">
                    Import an existing Excel/CSV logbook right now, explore with realistic training sample data, or begin with an empty vault.
                  </p>
                </div>

                <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
                  <button
                    type="button"
                    onClick={handlePrepareImporter}
                    disabled={busy}
                    className={`rounded-xl border-2 p-4 text-left transition ${
                      dataChoice === "import"
                        ? "border-mo-navy bg-mo-navy/5 dark:border-mo-gold dark:bg-mo-gold/10"
                        : "border-slate-200 hover:border-slate-300 dark:border-slate-800"
                    }`}
                  >
                    <FileSpreadsheet className="h-5 w-5 text-emerald-700 dark:text-emerald-400" />
                    <div className="mt-2 text-sm font-semibold text-slate-900 dark:text-white">
                      Import Existing Spreadsheet
                    </div>
                    <p className="mt-1 text-xs text-slate-600 dark:text-slate-400">
                      Map columns visually from .xlsx, .xls, .xlsm, or .csv files.
                    </p>
                  </button>

                  <button
                    type="button"
                    onClick={() => setDataChoice("sample")}
                    disabled={busy}
                    className={`rounded-xl border-2 p-4 text-left transition ${
                      dataChoice === "sample"
                        ? "border-mo-navy bg-mo-navy/5 dark:border-mo-gold dark:bg-mo-gold/10"
                        : "border-slate-200 hover:border-slate-300 dark:border-slate-800"
                    }`}
                  >
                    <Sparkles className="h-5 w-5 text-teal-700 dark:text-teal-300" />
                    <div className="mt-2 text-sm font-semibold text-slate-900 dark:text-white">
                      Load Sample Data
                    </div>
                    <p className="mt-1 text-xs text-slate-600 dark:text-slate-400">
                      Pre-loads sample sites, rifles, pistols, BOMs, ammo, and transfers for training.
                    </p>
                  </button>

                  <button
                    type="button"
                    onClick={() => setDataChoice("clean")}
                    disabled={busy}
                    className={`rounded-xl border-2 p-4 text-left transition ${
                      dataChoice === "clean"
                        ? "border-mo-navy bg-mo-navy/5 dark:border-mo-gold dark:bg-mo-gold/10"
                        : "border-slate-200 hover:border-slate-300 dark:border-slate-800"
                    }`}
                  >
                    <Database className="h-5 w-5 text-slate-500" />
                    <div className="mt-2 text-sm font-semibold text-slate-900 dark:text-white">
                      Start with Clean Armory
                    </div>
                    <p className="mt-1 text-xs text-slate-600 dark:text-slate-400">
                      Empty inventory with 150+ calibers, 160+ makers, and BOM blueprints ready to use.
                    </p>
                  </button>
                </div>

                {dataChoice === "import" && (
                  <div className="pt-2">
                    {busy && !initializedForImport ? (
                      <div className="flex items-center justify-center gap-2 py-8 text-sm text-slate-600">
                        <Loader2 className="h-5 w-5 animate-spin" />
                        Preparing local vault for spreadsheet import...
                      </div>
                    ) : (
                      <SpreadsheetImportPanel
                        sites={createdSites}
                        defaultSiteId={createdSites[0]?.id}
                        onImportComplete={(res) => setImportResult(res)}
                      />
                    )}
                  </div>
                )}
              </div>
            )}

            {/* STEP 4 */}
            {step === 4 && (
              <div className="space-y-6 py-4 text-center">
                <div className="mx-auto flex h-16 w-16 items-center justify-center rounded-full bg-emerald-100 text-emerald-700 dark:bg-emerald-950 dark:text-emerald-300">
                  <CheckCircle2 className="h-9 w-9" />
                </div>
                <div>
                  <h2 className="text-2xl font-semibold text-slate-900 dark:text-white">
                    Your Armory Workstation Is Ready!
                  </h2>
                  <p className="mx-auto mt-2 max-w-lg text-sm text-slate-600 dark:text-slate-400">
                    The tamper-evident SHA-256 audit ledger is active, all reference catalogs are installed, and your primary storage vault is ready for daily operations.
                  </p>
                </div>

                <div className="mx-auto grid max-w-xl grid-cols-1 gap-3 text-left sm:grid-cols-2">
                  <div className="rounded-xl border border-slate-200 bg-slate-50 p-3.5 dark:border-slate-800 dark:bg-slate-800/40">
                    <div className="text-xs font-semibold text-slate-500">Agency</div>
                    <div className="mt-0.5 text-sm font-semibold text-slate-900 dark:text-white">{agencyName}</div>
                  </div>
                  <div className="rounded-xl border border-slate-200 bg-slate-50 p-3.5 dark:border-slate-800 dark:bg-slate-800/40">
                    <div className="text-xs font-semibold text-slate-500">Primary Vault</div>
                    <div className="mt-0.5 text-sm font-semibold text-slate-900 dark:text-white">
                      {siteName} ({siteCode})
                    </div>
                  </div>
                  <div className="rounded-xl border border-slate-200 bg-slate-50 p-3.5 dark:border-slate-800 dark:bg-slate-800/40">
                    <div className="text-xs font-semibold text-slate-500">Administrator</div>
                    <div className="mt-0.5 text-sm font-semibold text-slate-900 dark:text-white">
                      {firstName} {lastName} ({username})
                    </div>
                  </div>
                  <div className="rounded-xl border border-slate-200 bg-slate-50 p-3.5 dark:border-slate-800 dark:bg-slate-800/40">
                    <div className="text-xs font-semibold text-slate-500">Starting Inventory</div>
                    <div className="mt-0.5 text-sm font-semibold text-slate-900 dark:text-white">
                      {importResult
                        ? `${importResult.imported_count} Assets Imported from Spreadsheet`
                        : dataChoice === "sample"
                        ? "Training Sample Dataset"
                        : "Clean Armory Ready"}
                    </div>
                  </div>
                </div>

                <div className="pt-2">
                  <button
                    type="button"
                    disabled={busy}
                    onClick={handleLaunchDashboard}
                    className="btn-primary px-8 py-3.5 text-base"
                  >
                    {busy ? (
                      <Loader2 className="h-5 w-5 animate-spin" />
                    ) : (
                      <ShieldCheck className="h-5 w-5" />
                    )}
                    Open Armory Command Dashboard
                  </button>
                </div>
              </div>
            )}
          </div>

          {/* Wizard Footer Nav */}
          {step < 4 && (
            <div className="flex items-center justify-between border-t border-slate-200 bg-slate-50 px-6 py-4 dark:border-slate-800 dark:bg-slate-900/90">
              <button
                type="button"
                disabled={step === 1 || busy || initializedForImport}
                onClick={() => {
                  setError(null);
                  setStep((s) => (s > 1 ? ((s - 1) as 1 | 2 | 3 | 4) : s));
                }}
                className="btn-secondary"
              >
                <ArrowLeft className="h-4 w-4" />
                Back
              </button>

              {step === 1 && (
                <button
                  type="button"
                  onClick={() => {
                    const msg = validateStep1();
                    if (msg) {
                      setError(msg);
                      return;
                    }
                    setError(null);
                    setStep(2);
                  }}
                  className="btn-primary"
                >
                  Next: Agency &amp; Storage Site
                  <ArrowRight className="h-4 w-4" />
                </button>
              )}

              {step === 2 && (
                <button
                  type="button"
                  onClick={() => {
                    const msg = validateStep2();
                    if (msg) {
                      setError(msg);
                      return;
                    }
                    setError(null);
                    setStep(3);
                  }}
                  className="btn-primary"
                >
                  Next: Load Inventory
                  <ArrowRight className="h-4 w-4" />
                </button>
              )}

              {step === 3 && (
                <button
                  type="button"
                  disabled={busy}
                  onClick={handleFinalizeStep3}
                  className="btn-primary"
                >
                  {busy ? (
                    <Loader2 className="h-4 w-4 animate-spin" />
                  ) : (
                    <CheckCircle2 className="h-4 w-4" />
                  )}
                  {busy ? "Setting Up Armory..." : "Finish Setup & Continue"}
                </button>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
