import React, { useEffect, useState } from "react";
import { ChevronRight, Loader2, RefreshCw } from "lucide-react";
import { useApp } from "../../context/AppContext";
import { api, extractErrorMessage } from "../../lib/api";
import { daysUntil, formatCategory, formatDate, formatNumber } from "../../lib/format";
import type { DashboardAnalyticsDto } from "../../types/models";
import { StatusBadge } from "../common/StatusBadge";
import { RelationalCharts } from "../visualizations/RelationalCharts";

export const DashboardView: React.FC = () => {
  const {
    sites,
    setActiveView,
    navigateToInventory,
    dataRevision,
    addToast,
  } = useApp();

  const [selectedSiteId, setSelectedSiteId] = useState<string>("");
  const [analytics, setAnalytics] = useState<DashboardAnalyticsDto | null>(null);
  const [chartsOpen, setChartsOpen] = useState(false);
  const [loading, setLoading] = useState(true);

  const loadAnalytics = async () => {
    setLoading(true);
    try {
      const data = await api.getDashboardAnalytics(selectedSiteId || null);
      setAnalytics(data);
    } catch (err) {
      addToast("error", "Could not refresh overview", extractErrorMessage(err), {
        label: "Retry",
        onClick: () => void loadAnalytics(),
      });
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    let active = true;
    setLoading(true);
    api
      .getDashboardAnalytics(selectedSiteId || null)
      .then((d) => {
        if (active) setAnalytics(d);
      })
      .catch((err) => {
        if (active) addToast("error", "Could not load overview", extractErrorMessage(err));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [selectedSiteId, dataRevision, addToast]);

  const activeAttentionCount = analytics
    ? [
        analytics.overdue_checkouts,
        analytics.overdue_maintenance,
        analytics.expiring_transfers,
        analytics.low_stock_ammo_lots,
      ].reduce((acc, n) => acc + n, 0)
    : 0;

  return (
    <div className="space-y-5">
      {/* Header Row */}
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold tracking-tight text-ink-primary">
            Overview
          </h1>
          <p className="mt-0.5 text-xs text-ink-secondary">
            {selectedSiteId
              ? sites.find((s) => s.id === selectedSiteId)?.name ?? "Selected site"
              : `${sites.length} storage site${sites.length === 1 ? "" : "s"}`}
          </p>
        </div>
        <div className="flex items-center gap-2.5">
          <select
            className="input-field w-56"
            value={selectedSiteId}
            onChange={(e) => setSelectedSiteId(e.target.value)}
            aria-label="Filter dashboard by storage site"
          >
            <option value="">All Storage Sites ({sites.length})</option>
            {sites.map((s) => (
              <option key={s.id} value={s.id}>
                {s.name} ({s.code})
              </option>
            ))}
          </select>
          <button type="button" onClick={loadAnalytics} className="btn-secondary">
            <RefreshCw className={`h-4 w-4 text-ink-secondary ${loading ? "animate-spin" : ""}`} />
            Refresh
          </button>
        </div>
      </div>

      {loading && !analytics ? (
        <div className="flex justify-center py-16 text-ink-muted">
          <Loader2 className="h-6 w-6 animate-spin" />
        </div>
      ) : analytics ? (
        <>
          {/* 5-Column KPI Ledger Strip */}
          <div className="card grid grid-cols-2 divide-y divide-line-subtle overflow-hidden sm:grid-cols-5 sm:divide-x sm:divide-y-0">
            {[
              { label: "Active assets", value: analytics.total_assets, status: null, warn: false },
              { label: "In vault", value: analytics.in_vault, status: "in_vault", warn: false },
              { label: "Checked out", value: analytics.checked_out, status: "checked_out", warn: false },
              { label: "In repair", value: analytics.in_repair, status: "in_repair", warn: analytics.in_repair > 0 },
              { label: "Transfers", value: analytics.in_transit_or_temp, status: "transfers", warn: false },
            ].map(({ label, value, status, warn }) => (
              <button
                type="button"
                key={label}
                onClick={() =>
                  status === "transfers"
                    ? setActiveView("transfers")
                    : navigateToInventory({ siteId: selectedSiteId || null, status })
                }
                className="group px-5 py-4 text-left transition-colors duration-150 hover:bg-surface-hover active:bg-surface-selected"
              >
                <span className="kicker block group-hover:text-ink-primary">{label}</span>
                <span
                  className={`mt-1.5 block text-3xl font-semibold tracking-tight tabular-nums ${
                    warn ? "text-signal-warn-text" : "text-ink-primary"
                  }`}
                >
                  {formatNumber(value)}
                </span>
              </button>
            ))}
          </div>

          <div className="grid gap-5 lg:grid-cols-2">
            {/* Needs Attention Queue */}
            <section className="card p-5">
              <div className="mb-3 flex items-center justify-between gap-2">
                <h2 className="text-[15px] font-semibold text-ink-primary">Needs attention</h2>
                <span className="rounded-full border border-line-subtle bg-surface-sunken px-2.5 py-0.5 font-mono text-[10px] font-semibold uppercase tracking-wider text-ink-muted">
                  {activeAttentionCount} active
                </span>
              </div>
              {(
                [
                  ["custody", "Overdue returns", analytics.overdue_checkouts],
                  ["maintenance", "Overdue maintenance", analytics.overdue_maintenance],
                  ["transfers", "Transfers expiring soon", analytics.expiring_transfers],
                  ["ammo", "Low stock lots", analytics.low_stock_ammo_lots],
                ] as const
              ).map(([view, label, count]) => (
                <button
                  type="button"
                  key={view}
                  onClick={() => setActiveView(view)}
                  className="group flex w-full items-center gap-3 border-t border-line-subtle py-3 text-sm transition-colors hover:text-accent-text"
                >
                  <span
                    className={`h-2 w-2 shrink-0 rounded-full ${
                      count > 0 ? "bg-signal-warn-text" : "bg-line-strong"
                    }`}
                  />
                  <span className="text-ink-primary group-hover:underline">{label}</span>
                  <strong
                    className={`ml-auto font-mono text-xs font-semibold tabular-nums ${
                      count > 0 ? "text-ink-primary" : "text-ink-muted"
                    }`}
                  >
                    {formatNumber(count)}
                  </strong>
                  <ChevronRight className="h-4 w-4 text-ink-muted transition-transform duration-150 group-hover:translate-x-0.5" />
                </button>
              ))}
            </section>

            {/* Assets by Category */}
            <section className="card p-5">
              <div className="mb-3 flex items-center justify-between gap-2">
                <h2 className="text-[15px] font-semibold text-ink-primary">Assets by category</h2>
                <span className="rounded-full border border-line-subtle bg-surface-sunken px-2.5 py-0.5 font-mono text-[10px] font-semibold uppercase tracking-wider text-ink-muted">
                  Top 5
                </span>
              </div>
              {analytics.by_category.slice(0, 5).map(({ label, count, id }) => (
                <button
                  key={label}
                  type="button"
                  onClick={() =>
                    navigateToInventory({ category: id ?? label, siteId: selectedSiteId || null })
                  }
                  className="group flex w-full items-center gap-3 py-2 text-sm"
                >
                  <span
                    title={formatCategory(label)}
                    className="w-36 truncate text-left text-[13px] text-ink-primary group-hover:underline"
                  >
                    {formatCategory(label)}
                  </span>
                  <span className="h-2 flex-1 overflow-hidden rounded-full bg-surface-sunken">
                    <span
                      className="block h-full rounded-full bg-accent-bar transition-all duration-300 ease-out-expo"
                      style={{
                        width: `${(100 * count) / Math.max(1, analytics.total_assets, count)}%`,
                      }}
                    />
                  </span>
                  <span className="w-10 text-right font-mono text-xs font-semibold tabular-nums text-ink-secondary">
                    {formatNumber(count)}
                  </span>
                </button>
              ))}
              {!analytics.by_category.length && (
                <p className="text-sm text-ink-muted">No assets at this site.</p>
              )}
            </section>
          </div>

          {/* Progressive Disclosure: Inventory Charts */}
          <details
            className="card disclosure px-5"
            onToggle={(e) => setChartsOpen(e.currentTarget.open)}
          >
            <summary>
              Explore inventory charts
              <small>Relational flow, calibers, and manufacturers</small>
            </summary>
            {chartsOpen && (
              <div className="pb-5">
                <RelationalCharts
                  analytics={analytics}
                  onDrilldown={(filter) =>
                    navigateToInventory({ siteId: selectedSiteId || null, ...filter })
                  }
                />
              </div>
            )}
          </details>

          {/* Temporary Transfers */}
          <section className="card p-5">
            <div className="mb-4 flex items-center justify-between gap-3">
              <div>
                <h3 className="text-[15px] font-semibold text-ink-primary">
                  Temporary transfers
                </h3>
                <p className="mt-0.5 text-xs text-ink-secondary">
                  Equipment loaned between sites with scheduled return dates.
                </p>
              </div>
              <button
                type="button"
                onClick={() => setActiveView("transfers")}
                className="btn-secondary btn-sm"
              >
                Manage transfers
              </button>
            </div>

            {analytics.active_temp_transfers.length === 0 ? (
              <div className="squircle-mid border border-dashed border-line-strong p-6 text-center text-xs text-ink-muted">
                No active temporary inter-site transfers right now.
              </div>
            ) : (
              <div className="space-y-3">
                {analytics.active_temp_transfers.map((tr) => {
                  const days = daysUntil(tr.expires_at);
                  const urgent = tr.is_overdue || (days !== null && days <= 3);
                  return (
                    <div
                      key={tr.id}
                      className={`squircle-mid flex flex-wrap items-center justify-between gap-4 border p-4 ${
                        urgent
                          ? "border-signal-danger-border bg-signal-danger-bg"
                          : tr.is_expiring_soon
                          ? "border-signal-warn-border bg-signal-warn-bg"
                          : "border-line-subtle bg-surface-sunken"
                      }`}
                    >
                      <div>
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="font-mono text-xs font-semibold text-accent-text">
                            {tr.transfer_number}
                          </span>
                          <StatusBadge status={tr.status} />
                          <span className="text-xs font-medium text-ink-secondary">
                            {tr.items.length} item{tr.items.length === 1 ? "" : "s"}
                          </span>
                        </div>
                        <div className="mt-1.5 text-sm font-semibold text-ink-primary">
                          {tr.origin_site_name} → {tr.dest_site_name}
                        </div>
                      </div>
                      <div className="text-right">
                        <div className="text-xs text-ink-secondary">
                          Return due {formatDate(tr.expires_at)}
                        </div>
                        <div
                          className={`mt-0.5 text-sm font-semibold tabular-nums ${
                            urgent
                              ? "text-signal-danger-text"
                              : tr.is_expiring_soon
                              ? "text-signal-warn-text"
                              : "text-signal-ok-text"
                          }`}
                        >
                          {days === null
                            ? "No expiry"
                            : days < 0
                            ? `${Math.abs(days)} days overdue`
                            : days === 0
                            ? "Due today"
                            : `${days} days remaining`}
                        </div>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </section>
        </>
      ) : null}
    </div>
  );
};
