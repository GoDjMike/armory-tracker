import React, { useEffect, useState } from "react";
import {
  CheckCircle2,
  Cloud,
  Database,
  Edit3,
  KeyRound,
  Loader2,
  Network,
  Plus,
  Sparkles,
  Users,
} from "lucide-react";
import { useApp } from "../../context/AppContext";
import { api, extractErrorMessage, newClientOpId } from "../../lib/api";
import { formatRole, USER_ROLES } from "../../lib/format";
import type { EntraConfigDto, UserDto } from "../../types/models";
import { ConfirmModal } from "../common/ConfirmModal";
import { Modal } from "../common/Modal";

export const AdminSettingsView: React.FC = () => {
  const {
    systemStatus,
    sites,
    users,
    refreshReferenceData,
    refreshSystemStatus,
    bumpDataRevision,
    addToast,
  } = useApp();

  const [tab, setTab] = useState<"users" | "entra" | "lan" | "sample">("users");

  // User Create/Edit Modal
  const [userModalOpen, setUserModalOpen] = useState(false);
  const [editingUser, setEditingUser] = useState<UserDto | null>(null);
  const [uUsername, setUUsername] = useState("");
  const [uFirst, setUFirst] = useState("");
  const [uLast, setULast] = useState("");
  const [uEmail, setUEmail] = useState("");
  const [uBadge, setUBadge] = useState("");
  const [uRole, setURole] = useState("quartermaster");
  const [uSiteId, setUSiteId] = useState("");
  const [uPassword, setUPassword] = useState("");
  const [uPin, setUPin] = useState("");
  const [uActive, setUActive] = useState(true);
  const [savingUser, setSavingUser] = useState(false);

  // Entra ID Config
  const [entraCfg, setEntraCfg] = useState<EntraConfigDto>({
    tenant_id: "",
    client_id: "",
    redirect_port: 53682,
    role_group_mappings_json: {},
    enabled: false,
  });
  const [groupMapJson, setGroupMapJson] = useState("{}");
  const [savingEntra, setSavingEntra] = useState(false);

  // LAN Hub Mode
  const [lanMode, setLanMode] = useState(systemStatus?.lan_hub_mode ?? "standalone");
  const [lanPort, setLanPort] = useState(String(systemStatus?.lan_hub_port ?? 8787));
  const [lanRemoteUrl, setLanRemoteUrl] = useState(systemStatus?.lan_hub_url ?? "");
  const [savingLan, setSavingLan] = useState(false);

  // Sample data loader
  const [sampleConfirmOpen, setSampleConfirmOpen] = useState(false);
  const [loadingSample, setLoadingSample] = useState(false);

  useEffect(() => {
    api
      .getEntraConfig()
      .then((cfg) => {
        setEntraCfg(cfg);
        setGroupMapJson(JSON.stringify(cfg.role_group_mappings_json ?? {}, null, 2));
      })
      .catch(() => {});
  }, []);

  const openCreateUser = () => {
    setEditingUser(null);
    setUUsername("");
    setUFirst("");
    setULast("");
    setUEmail("");
    setUBadge("");
    setURole("quartermaster");
    setUSiteId(sites[0]?.id ?? "");
    setUPassword("");
    setUPin("");
    setUActive(true);
    setUserModalOpen(true);
  };

  const openEditUser = (u: UserDto) => {
    setEditingUser(u);
    setUUsername(u.username);
    setUFirst(u.first_name);
    setULast(u.last_name);
    setUEmail(u.email ?? "");
    setUBadge(u.badge_number ?? "");
    setURole(u.role);
    setUSiteId(u.default_site_id ?? "");
    setUPassword("");
    setUPin("");
    setUActive(u.active);
    setUserModalOpen(true);
  };

  const handleSaveUser = async (e: React.FormEvent) => {
    e.preventDefault();
    setSavingUser(true);
    try {
      if (editingUser) {
        await api.updateUser({
          client_op_id: newClientOpId(),
          user_id: editingUser.id,
          first_name: uFirst.trim() || null,
          last_name: uLast.trim() || null,
          email: uEmail.trim() || null,
          badge_number: uBadge.trim() || null,
          role: uRole,
          default_site_id: uSiteId || null,
          active: uActive,
          new_password: uPassword.trim() || null,
          new_pin: uPin.trim() || null,
        });
        addToast("success", "Staff Account Updated", `${uFirst} ${uLast} updated.`);
      } else {
        await api.createUser({
          client_op_id: newClientOpId(),
          username: uUsername.trim(),
          first_name: uFirst.trim(),
          last_name: uLast.trim(),
          email: uEmail.trim() || null,
          badge_number: uBadge.trim() || null,
          role: uRole,
          password: uPassword.trim() || null,
          pin: uPin.trim() || null,
          default_site_id: uSiteId || null,
          auth_source: "local",
          entra_oid: null,
        });
        addToast("success", "Staff Account Created", `${uFirst} ${uLast} can now sign in.`);
      }
      await refreshReferenceData();
      setUserModalOpen(false);
    } catch (err) {
      addToast("error", "Could not save user", extractErrorMessage(err));
    } finally {
      setSavingUser(false);
    }
  };

  const handleSaveEntra = async (e: React.FormEvent) => {
    e.preventDefault();
    let parsedMap: Record<string, string> = {};
    try {
      parsedMap = JSON.parse(groupMapJson || "{}");
    } catch {
      addToast("error", "Invalid JSON", "Group-to-Role mapping must be valid JSON.");
      return;
    }
    setSavingEntra(true);
    try {
      const saved = await api.saveEntraConfig({
        ...entraCfg,
        role_group_mappings_json: parsedMap,
      });
      setEntraCfg(saved);
      await refreshSystemStatus();
      addToast("success", "Microsoft Entra ID Saved", "Entra ID authentication settings updated.");
    } catch (err) {
      addToast("error", "Could not save Entra config", extractErrorMessage(err));
    } finally {
      setSavingEntra(false);
    }
  };

  const handleSaveLan = async (e: React.FormEvent) => {
    e.preventDefault();
    setSavingLan(true);
    try {
      await api.configureLanHub(
        lanMode,
        Number(lanPort) || 8787,
        lanMode === "client" ? lanRemoteUrl.trim() || null : null
      );
      await refreshSystemStatus();
      addToast("success", "LAN Hub Mode Updated", `Workstation mode set to ${lanMode.toUpperCase()}.`);
    } catch (err) {
      addToast("error", "LAN Hub Configuration Failed", extractErrorMessage(err));
    } finally {
      setSavingLan(false);
    }
  };

  const handleLoadSampleData = async () => {
    setLoadingSample(true);
    try {
      await api.loadSampleData(newClientOpId());
      await Promise.all([refreshSystemStatus(), refreshReferenceData()]);
      bumpDataRevision();
      setSampleConfirmOpen(false);
      addToast(
        "success",
        "Sample Dataset Loaded",
        "Sample sites, firearms, BOM parts, ammo lots, and transfers are ready."
      );
    } catch (err) {
      addToast("error", "Could not load sample data", extractErrorMessage(err));
    } finally {
      setLoadingSample(false);
    }
  };

  return (
    <div className="space-y-6">
      <div>
        <h1 className="text-2xl font-semibold text-mo-navy dark:text-white">
          Administration &amp; System Settings
        </h1>
        <p className="text-sm text-slate-600 dark:text-slate-400">
          Manage offline &amp; Entra ID staff accounts, Microsoft Entra SSO, LAN Hub multi-PC sync, and training datasets.
        </p>
      </div>

      {/* Tabs */}
      <div className="flex flex-wrap gap-1 border-b border-slate-200 dark:border-slate-800">
        {[
          { id: "users" as const, label: `Staff & Roles (${users.length})`, icon: Users },
          { id: "entra" as const, label: "Microsoft Entra ID", icon: Cloud },
          { id: "lan" as const, label: "LAN Hub Multi-PC Sync", icon: Network },
          { id: "sample" as const, label: "Training Sample Data", icon: Database },
        ].map((t) => {
          const Icon = t.icon;
          return (
            <button
              key={t.id}
              type="button"
              onClick={() => setTab(t.id)}
              className={`inline-flex items-center gap-2 border-b-2 px-4 py-2.5 text-sm font-semibold transition ${
                tab === t.id
                  ? "border-mo-navy text-mo-navy dark:border-mo-gold dark:text-teal-300"
                  : "border-transparent text-slate-500 hover:text-slate-800 dark:text-slate-400"
              }`}
            >
              <Icon className="h-4 w-4" />
              {t.label}
            </button>
          );
        })}
      </div>

      {/* USERS TAB */}
      {tab === "users" && (
        <div className="space-y-4">
          <div className="flex justify-end">
            <button type="button" onClick={openCreateUser} className="btn-primary">
              <Plus className="h-4 w-4" />
              Add Staff Account
            </button>
          </div>
          <div className="card overflow-hidden">
            <table className="min-w-full divide-y divide-slate-200 text-xs dark:divide-slate-800">
              <thead className="bg-slate-50 dark:bg-slate-800/50">
                <tr>
                  <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Staff Member</th>
                  <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Username &amp; Badge</th>
                  <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Role</th>
                  <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Auth / PIN</th>
                  <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Status</th>
                  <th className="px-4 py-2.5 text-right font-semibold uppercase text-slate-500">Edit</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
                {users.map((u) => (
                  <tr key={u.id} className="hover:bg-slate-50 dark:hover:bg-slate-800/40">
                    <td className="px-4 py-3">
                      <div className="font-semibold text-slate-900 dark:text-white">
                        {u.first_name} {u.last_name}
                      </div>
                      <div className="text-xs text-slate-500">{u.email || "No email"}</div>
                    </td>
                    <td className="px-4 py-3 font-mono">
                      <div>{u.username}</div>
                      {u.badge_number && (
                        <div className="text-xs text-slate-500">Badge #{u.badge_number}</div>
                      )}
                    </td>
                    <td className="px-4 py-3 font-semibold">{formatRole(u.role)}</td>
                    <td className="px-4 py-3">
                      <span className="rounded bg-slate-100 px-1.5 py-0.5 text-xs font-semibold dark:bg-slate-800">
                        {u.auth_source}
                      </span>
                      {u.has_pin && (
                        <span className="ml-1.5 inline-flex items-center gap-0.5 rounded bg-emerald-100 px-1.5 py-0.5 text-xs font-semibold text-emerald-800">
                          <KeyRound className="h-2.5 w-2.5" /> PIN Set
                        </span>
                      )}
                    </td>
                    <td className="px-4 py-3">
                      <span
                        className={`rounded-full px-2 py-0.5 text-xs font-semibold ${
                          u.active
                            ? "bg-emerald-100 text-emerald-800"
                            : "bg-red-100 text-red-800"
                        }`}
                      >
                        {u.active ? "Active" : "Deactivated"}
                      </span>
                    </td>
                    <td className="px-4 py-3 text-right">
                      <button
                        type="button"
                        onClick={() => openEditUser(u)}
                        className="btn-secondary btn-sm"
                      >
                        <Edit3 className="h-3.5 w-3.5" />
                        Edit / Reset
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {/* ENTRA ID TAB */}
      {tab === "entra" && (
        <form onSubmit={handleSaveEntra} className="card max-w-3xl space-y-4 p-6">
          <div className="flex items-center justify-between">
            <div>
              <h2 className="text-base font-semibold text-slate-900 dark:text-white">
                Microsoft Entra ID (Azure AD) Integration
              </h2>
              <p className="text-xs text-slate-500">
                Uses OAuth2 Authorization Code + PKCE on localhost with encrypted DPAPI token cache.
              </p>
            </div>
            <label className="flex cursor-pointer items-center gap-2 text-sm font-semibold">
              <input
                type="checkbox"
                checked={entraCfg.enabled}
                onChange={(e) => setEntraCfg((c) => ({ ...c, enabled: e.target.checked }))}
                className="h-4 w-4 rounded"
              />
              Enable Entra Sign-In
            </label>
          </div>

          <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
            <div>
              <label className="field-label">Microsoft Entra Tenant ID</label>
              <input
                type="text"
                className="input-field font-mono text-xs"
                value={entraCfg.tenant_id}
                onChange={(e) => setEntraCfg((c) => ({ ...c, tenant_id: e.target.value }))}
              />
            </div>
            <div>
              <label className="field-label">Application (Client) ID</label>
              <input
                type="text"
                className="input-field font-mono text-xs"
                value={entraCfg.client_id}
                onChange={(e) => setEntraCfg((c) => ({ ...c, client_id: e.target.value }))}
              />
            </div>
            <div>
              <label className="field-label">Localhost Loopback Redirect Port</label>
              <input
                type="number"
                className="input-field font-mono"
                value={entraCfg.redirect_port}
                onChange={(e) =>
                  setEntraCfg((c) => ({ ...c, redirect_port: Number(e.target.value) || 53682 }))
                }
              />
            </div>
          </div>

          <div>
            <label className="field-label">
              Entra Security Group ID → Armory Role Mapping (JSON)
            </label>
            <textarea
              className="input-field min-h-[120px] font-mono text-xs"
              placeholder={'{\n  "group-guid-armorers": "armorer",\n  "group-guid-captains": "site_admin"\n}'}
              value={groupMapJson}
              onChange={(e) => setGroupMapJson(e.target.value)}
            />
          </div>

          <div className="flex justify-end">
            <button type="submit" disabled={savingEntra} className="btn-primary">
              {savingEntra ? <Loader2 className="h-4 w-4 animate-spin" /> : <CheckCircle2 className="h-4 w-4" />}
              Save Microsoft Entra Settings
            </button>
          </div>
        </form>
      )}

      {/* LAN HUB TAB */}
      {tab === "lan" && (
        <form onSubmit={handleSaveLan} className="card max-w-3xl space-y-5 p-6">
          <div>
            <h2 className="text-base font-semibold text-slate-900 dark:text-white">
              Multi-Workstation LAN Hub Mode
            </h2>
            <p className="text-xs text-slate-500">
              Run 100% standalone on one Windows 11 PC, or host an embedded local LAN Hub so multiple armory counter workstations share the same vault safely.
            </p>
          </div>

          <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
            {[
              {
                id: "standalone",
                title: "Standalone PC",
                desc: "Single offline SQLite vault database on this workstation.",
              },
              {
                id: "server",
                title: "Host LAN Server",
                desc: "Serve this armory's SQLite WAL database over your secure internal agency LAN.",
              },
              {
                id: "client",
                title: "Connect to LAN Hub",
                desc: "Sync this counter PC with another workstation hosting the LAN Hub.",
              },
            ].map((m) => (
              <button
                key={m.id}
                type="button"
                onClick={() => setLanMode(m.id)}
                className={`rounded-xl border-2 p-4 text-left transition ${
                  lanMode === m.id
                    ? "border-mo-navy bg-mo-navy/5 dark:border-mo-gold dark:bg-mo-gold/10"
                    : "border-slate-200 dark:border-slate-800"
                }`}
              >
                <div className="text-sm font-semibold">{m.title}</div>
                <p className="mt-1 text-xs text-slate-500">{m.desc}</p>
              </button>
            ))}
          </div>

          <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
            <div>
              <label className="field-label">LAN Hub Port</label>
              <input
                type="number"
                className="input-field font-mono"
                value={lanPort}
                onChange={(e) => setLanPort(e.target.value)}
              />
            </div>
            {lanMode === "client" && (
              <div>
                <label className="field-label">Primary LAN Hub URL *</label>
                <input
                  type="text"
                  className="input-field font-mono"
                  placeholder="http://192.168.10.50:8787"
                  value={lanRemoteUrl}
                  onChange={(e) => setLanRemoteUrl(e.target.value)}
                />
              </div>
            )}
          </div>

          <div className="flex justify-end">
            <button type="submit" disabled={savingLan} className="btn-primary">
              {savingLan ? <Loader2 className="h-4 w-4 animate-spin" /> : <Network className="h-4 w-4" />}
              Apply LAN Hub Configuration
            </button>
          </div>
        </form>
      )}

      {/* SAMPLE DATA TAB */}
      {tab === "sample" && (
        <div className="card max-w-2xl space-y-4 p-6">
          <div className="flex items-start gap-3">
            <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-mo-gold-pale text-teal-700 dark:text-teal-300">
              <Sparkles className="h-6 w-6" />
            </div>
            <div>
              <h2 className="text-base font-semibold text-slate-900 dark:text-white">
                Training &amp; Evaluation Sample Dataset
              </h2>
              <p className="mt-1 text-xs leading-relaxed text-slate-600 dark:text-slate-400">
                Populates realistic sample sites (Central Campus HQ, Troop A West Ridge, Troop C North Valley), patrol carbines, Glock/SIG pistols, Remington 870 shotguns, instantiated Bills of Materials, active temporary transfers, ammunition lots, and maintenance rules for staff training.
              </p>
            </div>
          </div>

          <div className="pt-2">
            <button
              type="button"
              onClick={() => setSampleConfirmOpen(true)}
              className="btn-gold"
            >
              <Database className="h-4 w-4" />
              Load Sample Dataset
            </button>
          </div>
        </div>
      )}

      {/* Create/Edit User Modal */}
      <Modal
        open={userModalOpen}
        onClose={() => setUserModalOpen(false)}
        title={editingUser ? `Edit Staff Member: ${editingUser.username}` : "Create Offline Staff Account"}
        size="md"
      >
        <form onSubmit={handleSaveUser} className="space-y-4">
          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            <div>
              <label className="field-label">First Name *</label>
              <input
                type="text"
                required
                className="input-field"
                value={uFirst}
                onChange={(e) => setUFirst(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">Last Name *</label>
              <input
                type="text"
                required
                className="input-field"
                value={uLast}
                onChange={(e) => setULast(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">Username *</label>
              <input
                type="text"
                required
                disabled={Boolean(editingUser)}
                className="input-field disabled:bg-slate-100 dark:disabled:bg-slate-800"
                value={uUsername}
                onChange={(e) => setUUsername(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">Badge / DSN #</label>
              <input
                type="text"
                className="input-field font-mono"
                value={uBadge}
                onChange={(e) => setUBadge(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">Work Email (Optional)</label>
              <input
                type="email"
                className="input-field"
                value={uEmail}
                onChange={(e) => setUEmail(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">Default Storage Site</label>
              <select
                className="input-field"
                value={uSiteId}
                onChange={(e) => setUSiteId(e.target.value)}
              >
                <option value="">All Sites / Unassigned</option>
                {sites.map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.name} ({s.code})
                  </option>
                ))}
              </select>
            </div>
          </div>

          <div>
            <label className="field-label">Armory Permission Role *</label>
            <select
              className="input-field"
              value={uRole}
              onChange={(e) => setURole(e.target.value)}
            >
              {USER_ROLES.map((r) => (
                <option key={r.value} value={r.value}>
                  {r.label} — {r.description}
                </option>
              ))}
            </select>
          </div>

          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            <div>
              <label className="field-label">
                {editingUser ? "Reset Password (Leave blank to keep)" : "Initial Password *"}
              </label>
              <input
                type="password"
                required={!editingUser}
                minLength={8}
                className="input-field"
                value={uPassword}
                onChange={(e) => setUPassword(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">
                {editingUser ? "Reset 4–8 digit PIN (Optional)" : "4–8 digit Quick PIN (Optional)"}
              </label>
              <input
                type="password"
                inputMode="numeric"
                maxLength={8}
                className="input-field font-mono"
                value={uPin}
                onChange={(e) => setUPin(e.target.value.replace(/\D/g, ""))}
              />
            </div>
          </div>

          {editingUser && (
            <label className="flex cursor-pointer items-center gap-2 text-sm font-semibold">
              <input
                type="checkbox"
                checked={uActive}
                onChange={(e) => setUActive(e.target.checked)}
                className="h-4 w-4 rounded"
              />
              Account Active (Uncheck to revoke sign-in access without deleting audit history)
            </label>
          )}

          <div className="flex justify-end gap-2 pt-2">
            <button type="button" className="btn-secondary" onClick={() => setUserModalOpen(false)}>
              Cancel
            </button>
            <button type="submit" disabled={savingUser} className="btn-primary">
              {savingUser ? "Saving..." : editingUser ? "Save Changes" : "Create Staff Account"}
            </button>
          </div>
        </form>
      </Modal>

      <ConfirmModal
        open={sampleConfirmOpen}
        onClose={() => setSampleConfirmOpen(false)}
        title="Load Training Sample Dataset?"
        description="This adds realistic sample sites, firearms with BOM blueprints, ammo lots, maintenance schedules, and sample transfers into your local vault. Existing records are preserved."
        confirmLabel="Load Sample Dataset"
        busy={loadingSample}
        onConfirm={handleLoadSampleData}
      />
    </div>
  );
};
