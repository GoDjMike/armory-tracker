import React, { useEffect, useState } from "react";
import {
  Building2,
  FolderKanban,
  Layers,
  Loader2,
  MapPin,
  Plus,
  Sparkles,
} from "lucide-react";
import { useApp } from "../../context/AppContext";
import { api, extractErrorMessage, newClientOpId } from "../../lib/api";
import type { FilterRuleGroup, SiteCustomFieldDef, SiteDto, SiteLocationDto } from "../../types/models";
import { createEmptyRuleGroup, RuleBuilder } from "../assets/RuleBuilder";
import { Modal } from "../common/Modal";

export const SitesManagerView: React.FC = () => {
  const {
    sites,
    assetGroups,
    calibers,
    manufacturers,
    refreshReferenceData,
    bumpDataRevision,
    addToast,
  } = useApp();

  const [activeSiteId, setActiveSiteId] = useState<string>(sites[0]?.id ?? "");
  const [locations, setLocations] = useState<SiteLocationDto[]>([]);
  const [loadingLocs, setLoadingLocs] = useState(false);

  // Create Site Modal
  const [siteModalOpen, setSiteModalOpen] = useState(false);
  const [siteName, setSiteName] = useState("");
  const [siteCode, setSiteCode] = useState("");
  const [siteDivision, setSiteDivision] = useState("");
  const [siteAddress, setSiteAddress] = useState("");
  const [tagPrefix, setTagPrefix] = useState("");
  const [customTypesText, setCustomTypesText] = useState("");
  const [customFieldLabel, setCustomFieldLabel] = useState("");
  const [customFieldDefs, setCustomFieldDefs] = useState<SiteCustomFieldDef[]>([]);
  const [savingSite, setSavingSite] = useState(false);

  // Create Location Modal
  const [locModalOpen, setLocModalOpen] = useState(false);
  const [locType, setLocType] = useState("vault");
  const [locName, setLocName] = useState("");
  const [locCode, setLocCode] = useState("");
  const [locParentId, setLocParentId] = useState("");
  const [locCapacity, setLocCapacity] = useState("");
  const [savingLoc, setSavingLoc] = useState(false);

  // Smart Group Modal
  const [groupModalOpen, setGroupModalOpen] = useState(false);
  const [groupName, setGroupName] = useState("");
  const [groupDesc, setGroupDesc] = useState("");
  const [groupRule, setGroupRule] = useState<FilterRuleGroup>(createEmptyRuleGroup());
  const [savingGroup, setSavingGroup] = useState(false);

  const activeSite: SiteDto | null =
    sites.find((s) => s.id === activeSiteId) ?? sites[0] ?? null;

  useEffect(() => {
    if (!activeSiteId && sites[0]) {
      setActiveSiteId(sites[0].id);
    }
  }, [sites, activeSiteId]);

  const loadLocations = async (sid: string) => {
    setLoadingLocs(true);
    try {
      const list = await api.listSiteLocations(sid);
      setLocations(list);
    } catch {
      setLocations([]);
    } finally {
      setLoadingLocs(false);
    }
  };

  useEffect(() => {
    if (activeSite) {
      void loadLocations(activeSite.id);
    }
  }, [activeSite]);

  const handleCreateSite = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!siteName.trim() || !siteCode.trim()) return;
    setSavingSite(true);
    try {
      const customTypes = customTypesText
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean);
      const created = await api.createSite({
        client_op_id: newClientOpId(),
        code: siteCode.trim().toUpperCase(),
        name: siteName.trim(),
        agency_division: siteDivision.trim() || null,
        address: siteAddress.trim() || null,
        tag_prefix: tagPrefix.trim().toUpperCase() || siteCode.trim().toUpperCase(),
        custom_asset_types_json: customTypes,
        custom_fields_schema_json: customFieldDefs as unknown as [],
      });
      await refreshReferenceData();
      bumpDataRevision();
      setActiveSiteId(created.id);
      setSiteModalOpen(false);
      setSiteName("");
      setSiteCode("");
      setSiteDivision("");
      setSiteAddress("");
      setTagPrefix("");
      setCustomTypesText("");
      setCustomFieldDefs([]);
      addToast("success", "Storage Site Created", `${created.name} (${created.code}) is ready.`);
    } catch (err) {
      addToast("error", "Could not create site", extractErrorMessage(err));
    } finally {
      setSavingSite(false);
    }
  };

  const handleCreateLocation = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!activeSite || !locName.trim() || !locCode.trim()) return;
    setSavingLoc(true);
    try {
      await api.createSiteLocation({
        siteId: activeSite.id,
        parentId: locParentId || null,
        locationType: locType,
        name: locName.trim(),
        code: locCode.trim().toUpperCase(),
        capacity: locCapacity ? Number(locCapacity) : null,
      });
      setLocModalOpen(false);
      setLocName("");
      setLocCode("");
      setLocParentId("");
      setLocCapacity("");
      await loadLocations(activeSite.id);
      addToast("success", "Vault Location Added", `${locName.trim()} created under ${activeSite.code}.`);
    } catch (err) {
      addToast("error", "Could not add location", extractErrorMessage(err));
    } finally {
      setSavingLoc(false);
    }
  };

  const handleCreateSmartGroup = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!groupName.trim()) return;
    setSavingGroup(true);
    try {
      await api.createAssetGroup({
        name: groupName.trim(),
        description: groupDesc.trim() || null,
        siteId: activeSite?.id ?? null,
        groupType: "smart",
        filterRuleJson: groupRule as unknown as null,
        assetIds: [],
      });
      await refreshReferenceData();
      setGroupModalOpen(false);
      setGroupName("");
      setGroupDesc("");
      addToast("success", "Smart Group Created", `"${groupName.trim()}" dynamically tracks matching assets.`);
    } catch (err) {
      addToast("error", "Could not create group", extractErrorMessage(err));
    } finally {
      setSavingGroup(false);
    }
  };

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold text-mo-navy dark:text-white">
            Storage Sites, Vault Locations &amp; Groups
          </h1>
          <p className="text-sm text-slate-600 dark:text-slate-400">
            Configure multiple armories, nested Vault → Safe → Rack → Bin trees, site custom fields, and Smart Groups.
          </p>
        </div>

        <div className="flex items-center gap-2.5">
          <button
            type="button"
            onClick={() => setGroupModalOpen(true)}
            className="btn-secondary"
          >
            <Sparkles className="h-4 w-4 text-teal-700 dark:text-teal-300" />
            New Smart Group
          </button>
          <button
            type="button"
            onClick={() => setSiteModalOpen(true)}
            className="btn-primary"
          >
            <Plus className="h-4 w-4" />
            Add Storage Site
          </button>
        </div>
      </div>

      {/* Site Cards + Selected Site Location Hierarchy */}
      <div className="grid grid-cols-1 gap-6 lg:grid-cols-12">
        {/* Left: Sites List */}
        <div className="space-y-3 lg:col-span-5">
          {sites.map((s) => {
            const selected = activeSite?.id === s.id;
            return (
              <button
                key={s.id}
                type="button"
                onClick={() => setActiveSiteId(s.id)}
                className={`card w-full p-4 text-left transition ${
                  selected
                    ? "border-2 border-mo-navy bg-mo-navy/5 dark:border-mo-gold dark:bg-mo-gold/10"
                    : "hover:border-slate-300 dark:hover:border-slate-700"
                }`}
              >
                <div className="flex items-start justify-between gap-2">
                  <div>
                    <div className="flex items-center gap-2">
                      <span className="rounded bg-mo-navy px-2 py-0.5 font-mono text-xs font-semibold text-white dark:bg-mo-gold dark:text-slate-950">
                        {s.code}
                      </span>
                      <span className="font-mono text-xs text-slate-500">
                        Prefix: {s.tag_prefix}
                      </span>
                    </div>
                    <h3 className="mt-1.5 text-base font-semibold text-slate-900 dark:text-white">
                      {s.name}
                    </h3>
                    {s.address && (
                      <div className="mt-0.5 flex items-center gap-1 text-xs text-slate-500">
                        <MapPin className="h-3 w-3" />
                        {s.address}
                      </div>
                    )}
                  </div>
                  <div className="text-right">
                    <div className="text-xl font-semibold text-mo-navy dark:text-teal-300">
                      {s.asset_count}
                    </div>
                    <div className="text-xs font-semibold text-slate-400">Assets</div>
                  </div>
                </div>
              </button>
            );
          })}
        </div>

        {/* Right: Locations & Site Config */}
        <div className="space-y-6 lg:col-span-7">
          {activeSite && (
            <div className="card p-5">
              <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
                <div>
                  <h2 className="flex items-center gap-2 text-base font-semibold text-slate-900 dark:text-white">
                    <Layers className="h-4 w-4 text-mo-navy dark:text-teal-300" />
                    Vault / Safe / Rack Locations — {activeSite.name}
                  </h2>
                  <p className="text-xs text-slate-500">
                    Organize physical storage shelves so officers can locate any firearm in seconds.
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => setLocModalOpen(true)}
                  className="btn-primary btn-sm"
                >
                  <Plus className="h-3.5 w-3.5" />
                  Add Vault / Rack / Bin
                </button>
              </div>

              {loadingLocs ? (
                <div className="py-8 text-center text-slate-500">
                  <Loader2 className="mx-auto h-5 w-5 animate-spin" />
                </div>
              ) : locations.length === 0 ? (
                <div className="rounded-lg border border-dashed border-slate-200 p-6 text-center text-xs text-slate-500 dark:border-slate-800">
                  No nested locations yet. Click "Add Vault / Rack / Bin" to map your armory cages and gun racks.
                </div>
              ) : (
                <div className="space-y-2">
                  {locations.map((loc) => {
                    const parent = locations.find((p) => p.id === loc.parent_id);
                    return (
                      <div
                        key={loc.id}
                        className="flex items-center justify-between rounded-lg border border-slate-200 bg-slate-50/70 px-3.5 py-2.5 text-xs dark:border-slate-800 dark:bg-slate-800/40"
                      >
                        <div>
                          <span className="mr-2 rounded bg-slate-200 px-1.5 py-0.5 text-xs font-semibold text-slate-700 dark:bg-slate-700 dark:text-slate-200">
                            {loc.location_type}
                          </span>
                          <strong className="text-sm text-slate-900 dark:text-white">
                            {loc.name}
                          </strong>
                          <span className="ml-2 font-mono text-slate-500">({loc.code})</span>
                          {parent && (
                            <span className="ml-2 text-slate-400">inside {parent.name}</span>
                          )}
                        </div>
                        {loc.capacity && (
                          <span className="font-mono text-slate-500">Cap: {loc.capacity}</span>
                        )}
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          )}

          {/* Static & Smart Asset Groups */}
          <div className="card p-5">
            <h2 className="mb-3 flex items-center gap-2 text-base font-semibold text-slate-900 dark:text-white">
              <FolderKanban className="h-4 w-4 text-mo-navy dark:text-teal-300" />
              Asset Groups ({assetGroups.length})
            </h2>
            {assetGroups.length === 0 ? (
              <p className="text-xs text-slate-500">
                No asset groups created yet. Select items in Inventory to create Static Groups, or click "New Smart Group" above for dynamic rule-based groups.
              </p>
            ) : (
              <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                {assetGroups.map((g) => (
                  <div
                    key={g.id}
                    className="rounded-lg border border-slate-200 p-3 text-xs dark:border-slate-800"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <strong className="text-sm text-slate-900 dark:text-white">{g.name}</strong>
                      <span
                        className={`rounded-full px-2 py-0.5 text-xs font-semibold ${
                          g.group_type === "smart"
                            ? "bg-amber-100 text-amber-900"
                            : "bg-slate-100 text-slate-700"
                        }`}
                      >
                        {g.group_type} • {g.member_count}
                      </span>
                    </div>
                    {g.description && <p className="mt-1 text-slate-500">{g.description}</p>}
                  </div>
                ))}
              </div>
            )}
          </div>
        </div>
      </div>

      {/* Add Storage Site Modal */}
      <Modal
        open={siteModalOpen}
        onClose={() => setSiteModalOpen(false)}
        title="Add storage site"
        size="md"
      >
        <form onSubmit={handleCreateSite} className="space-y-4">
          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            <div>
              <label className="field-label">Site Name *</label>
              <input
                type="text"
                required
                className="input-field"
                placeholder="e.g. Troop A Lee's Summit Armory"
                value={siteName}
                onChange={(e) => setSiteName(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">Short Site Code *</label>
              <input
                type="text"
                required
                className="input-field font-mono uppercase"
                placeholder="e.g. TROOP-A"
                value={siteCode}
                onChange={(e) => setSiteCode(e.target.value.toUpperCase())}
              />
            </div>
            <div>
              <label className="field-label">Division / Unit</label>
              <input
                type="text"
                className="input-field"
                placeholder="e.g. Field Operations Bureau"
                value={siteDivision}
                onChange={(e) => setSiteDivision(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">Asset Tag Prefix</label>
              <input
                type="text"
                className="input-field font-mono uppercase"
                placeholder="e.g. SITE-A"
                value={tagPrefix}
                onChange={(e) => setTagPrefix(e.target.value.toUpperCase())}
              />
            </div>
          </div>
          <div>
            <label className="field-label">Physical Address</label>
            <input
              type="text"
              className="input-field"
              value={siteAddress}
              onChange={(e) => setSiteAddress(e.target.value)}
            />
          </div>
          <div>
            <label className="field-label">Site-Specific Custom Asset Types (comma-separated)</label>
            <input
              type="text"
              className="input-field"
              placeholder="e.g. Thermal Monocular, Breaching Ram, Ballistic Shield"
              value={customTypesText}
              onChange={(e) => setCustomTypesText(e.target.value)}
            />
          </div>
          <div>
            <label className="field-label">Custom Metadata Fields for Assets at This Site</label>
            <div className="flex gap-2">
              <input
                type="text"
                className="input-field"
                placeholder="e.g. Patrol Car Rack #, Radio Pairing ID"
                value={customFieldLabel}
                onChange={(e) => setCustomFieldLabel(e.target.value)}
              />
              <button
                type="button"
                className="btn-secondary shrink-0"
                onClick={() => {
                  const lbl = customFieldLabel.trim();
                  if (!lbl) return;
                  const key = lbl.toLowerCase().replace(/[^a-z0-9]+/g, "_");
                  setCustomFieldDefs((prev) => [...prev, { key, label: lbl, type: "text" }]);
                  setCustomFieldLabel("");
                }}
              >
                Add Field
              </button>
            </div>
            {customFieldDefs.length > 0 && (
              <div className="mt-2 flex flex-wrap gap-1.5">
                {customFieldDefs.map((f) => (
                  <span
                    key={f.key}
                    className="rounded-full bg-slate-100 px-2.5 py-0.5 text-xs font-semibold text-slate-700 dark:bg-slate-800 dark:text-slate-200"
                  >
                    {f.label}
                  </span>
                ))}
              </div>
            )}
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <button type="button" className="btn-secondary" onClick={() => setSiteModalOpen(false)}>
              Cancel
            </button>
            <button type="submit" disabled={savingSite} className="btn-primary">
              {savingSite ? <Loader2 className="h-4 w-4 animate-spin" /> : <Building2 className="h-4 w-4" />}
              Create Storage Site
            </button>
          </div>
        </form>
      </Modal>

      {/* Add Location Modal */}
      <Modal
        open={locModalOpen}
        onClose={() => setLocModalOpen(false)}
        title={`Add Vault / Rack Location — ${activeSite?.name ?? ""}`}
        size="sm"
      >
        <form onSubmit={handleCreateLocation} className="space-y-3.5">
          <div>
            <label className="field-label">Location Type *</label>
            <select
              className="input-field"
              value={locType}
              onChange={(e) => setLocType(e.target.value)}
            >
              <option value="vault">Vault Room</option>
              <option value="safe">Armory Safe</option>
              <option value="cage">Wire Cage</option>
              <option value="rack">Rifle / Pistol Rack</option>
              <option value="bin">Parts / Optic Bin</option>
            </select>
          </div>
          <div>
            <label className="field-label">Location Name *</label>
            <input
              type="text"
              required
              className="input-field"
              placeholder="e.g. Patrol Carbine Rack A"
              value={locName}
              onChange={(e) => setLocName(e.target.value)}
            />
          </div>
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="field-label">Short Code *</label>
              <input
                type="text"
                required
                className="input-field font-mono uppercase"
                placeholder="RACK-A"
                value={locCode}
                onChange={(e) => setLocCode(e.target.value.toUpperCase())}
              />
            </div>
            <div>
              <label className="field-label">Capacity (Optional)</label>
              <input
                type="number"
                min={1}
                className="input-field"
                placeholder="24"
                value={locCapacity}
                onChange={(e) => setLocCapacity(e.target.value)}
              />
            </div>
          </div>
          <div>
            <label className="field-label">Inside Parent Location (Optional)</label>
            <select
              className="input-field"
              value={locParentId}
              onChange={(e) => setLocParentId(e.target.value)}
            >
              <option value="">Top-Level at Site</option>
              {locations.map((l) => (
                <option key={l.id} value={l.id}>
                  [{l.location_type.toUpperCase()}] {l.name}
                </option>
              ))}
            </select>
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <button type="button" className="btn-secondary" onClick={() => setLocModalOpen(false)}>
              Cancel
            </button>
            <button type="submit" disabled={savingLoc} className="btn-primary">
              {savingLoc ? "Saving..." : "Save Location"}
            </button>
          </div>
        </form>
      </Modal>

      {/* Create Smart Group Modal */}
      <Modal
        open={groupModalOpen}
        onClose={() => setGroupModalOpen(false)}
        title="Create Dynamic Smart Group"
        subtitle="Automatically stays up-to-date with every asset matching your visual rules."
        size="lg"
      >
        <form onSubmit={handleCreateSmartGroup} className="space-y-4">
          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            <div>
              <label className="field-label">Smart Group Name *</label>
              <input
                type="text"
                required
                className="input-field"
                placeholder="e.g. All SBR Rifles Under 16 Inches"
                value={groupName}
                onChange={(e) => setGroupName(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">Description</label>
              <input
                type="text"
                className="input-field"
                value={groupDesc}
                onChange={(e) => setGroupDesc(e.target.value)}
              />
            </div>
          </div>
          <RuleBuilder
            value={groupRule}
            onChange={setGroupRule}
            sites={sites}
            calibers={calibers}
            manufacturers={manufacturers}
          />
          <div className="flex justify-end gap-2 pt-2">
            <button type="button" className="btn-secondary" onClick={() => setGroupModalOpen(false)}>
              Cancel
            </button>
            <button type="submit" disabled={savingGroup} className="btn-primary">
              {savingGroup ? "Creating..." : "Create Smart Group"}
            </button>
          </div>
        </form>
      </Modal>
    </div>
  );
};
