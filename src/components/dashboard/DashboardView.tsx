import React, { useEffect, useState } from "react";
import {
  ChevronRight, Loader2, RefreshCw,
} from "lucide-react";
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
      addToast("error", "Dashboard Refresh Failed", extractErrorMessage(err));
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
        if (active) addToast("error", "Failed to load dashboard", extractErrorMessage(err));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [selectedSiteId, dataRevision, addToast]);

  return (
    <div className="space-y-6">
      {/* Header Row */}
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold text-mo-navy dark:text-white">
            Overview
          </h1>
        </div>
        <div className="flex items-center gap-3">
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
            <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} />
            Refresh
          </button>
        </div>
      </div>

      {loading && !analytics ? (
        <div className="flex justify-center py-16"><Loader2 className="h-6 w-6 animate-spin" /></div>
      ) : analytics ? (
        <>
          <div className="card grid grid-cols-5 divide-x divide-slate-200 py-2 dark:divide-slate-700">
            {[
              { label: "Active assets", value: analytics.total_assets, status: null },
              { label: "In vault", value: analytics.in_vault, status: "in_vault" },
              { label: "Checked out", value: analytics.checked_out, status: "checked_out" },
              { label: "In repair", value: analytics.in_repair, status: "in_repair" },
              { label: "Transfers", value: analytics.in_transit_or_temp, status: "transfers" },
            ].map(({ label, value, status }) => (
              <button type="button" key={label}
                onClick={() => status === "transfers" ? setActiveView("transfers")
                  : navigateToInventory({ siteId: selectedSiteId || null, status })}
                className="group px-4 py-3 text-left hover:bg-slate-50 dark:hover:bg-slate-800">
                <span className="text-sm text-slate-600 group-hover:underline dark:text-slate-300">{label}</span>
                <span className="mt-1 block text-3xl font-semibold tabular-nums">{formatNumber(value)}</span>
              </button>
            ))}
          </div>
          <div className="grid gap-5 lg:grid-cols-2">
            <section className="card p-5">
              <h2 className="mb-3 text-base font-semibold">Needs attention</h2>
              {([
                ["custody", "Overdue returns", analytics.overdue_checkouts],
                ["maintenance", "Overdue maintenance", analytics.overdue_maintenance],
                ["transfers", "Transfers expiring soon", analytics.expiring_transfers],
                ["ammo", "Low stock lots", analytics.low_stock_ammo_lots],
              ] as const).map(([view, label, count]) => (
                <button type="button" key={view} onClick={() => setActiveView(view)}
                  className="group flex w-full items-center gap-3 border-t border-slate-100 py-3 text-sm dark:border-slate-800">
                  <span className={`h-2 w-2 rounded-full ${count ? "bg-amber-600" : "bg-slate-300 dark:bg-slate-600"}`} />
                  <span className="group-hover:underline">{label}</span>
                  <strong className="ml-auto tabular-nums">{formatNumber(count)}</strong>
                  <ChevronRight className="h-4 w-4 text-slate-400" />
                </button>
              ))}
            </section>
            <section className="card p-5">
              <h2 className="mb-3 text-base font-semibold">Assets by category</h2>
              {analytics.by_category.slice(0, 5).map(({ label, count, id }) => (
                <button key={label} type="button"
                  onClick={() => navigateToInventory({ category: id ?? label, siteId: selectedSiteId || null })}
                  className="group flex w-full items-center gap-3 py-2 text-sm">
                  <span title={formatCategory(label)} className="w-36 truncate text-left group-hover:underline">{formatCategory(label)}</span>
                  <span className="h-2 flex-1 rounded bg-slate-100 dark:bg-slate-800">
                    <span className="block h-full rounded bg-teal-700 dark:bg-teal-400"
                      style={{ width: `${100 * count / Math.max(1, analytics.total_assets, count)}%` }} />
                  </span>
                  <span className="w-12 text-right tabular-nums">{formatNumber(count)}</span>
                </button>
              ))}
              {!analytics.by_category.length && <p className="text-sm text-slate-500">No assets at this site.</p>}
            </section>
          </div>
          <details className="card disclosure px-5" onToggle={e => setChartsOpen(e.currentTarget.open)}>
            <summary>Explore inventory charts</summary>
            {chartsOpen && <div className="pb-5"><RelationalCharts analytics={analytics}
              onDrilldown={filter => navigateToInventory({ siteId: selectedSiteId || null, ...filter })} /></div>}
          </details>

          {/* Temporary transfers */}
          <div className="card p-5">
            <div className="mb-4 flex items-center justify-between">
              <div>
                <h3 className="text-base font-semibold text-slate-900 dark:text-white">
                  Temporary transfers
                </h3>
                <p className="text-xs text-slate-500">
                  Equipment temporarily loaned between sites with scheduled return dates.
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
              <div className="rounded-lg border border-dashed border-slate-200 p-6 text-center text-xs text-slate-500 dark:border-slate-800">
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
                      className={`flex flex-wrap items-center justify-between gap-4 rounded-xl border p-4 ${
                        urgent
                          ? "border-red-300 bg-red-50/70 dark:border-red-900 dark:bg-red-950/30"
                          : tr.is_expiring_soon
                          ? "border-amber-300 bg-amber-50/70 dark:border-amber-900 dark:bg-amber-950/30"
                          : "border-slate-200 bg-slate-50/60 dark:border-slate-800 dark:bg-slate-800/30"
                      }`}
                    >
                      <div>
                        <div className="flex items-center gap-2">
                          <span className="font-mono text-sm font-semibold text-mo-navy dark:text-teal-300">
                            {tr.transfer_number}
                          </span>
                          <StatusBadge status={tr.status} />
                          <span className="text-xs font-semibold text-slate-600 dark:text-slate-300">
                            {tr.items.length} item{tr.items.length === 1 ? "" : "s"}
                          </span>
                        </div>
                        <div className="mt-1 text-sm font-semibold text-slate-900 dark:text-white">
                          {tr.origin_site_name} → {tr.dest_site_name}
                        </div>
                      </div>
                      <div className="text-right">
                        <div className="text-xs font-semibold text-slate-500">
                          Return Due: {formatDate(tr.expires_at)}
                        </div>
                        <div
                          className={`mt-0.5 text-sm font-semibold ${
                            urgent
                              ? "text-red-700 dark:text-red-400"
                              : tr.is_expiring_soon
                              ? "text-amber-700 dark:text-amber-400"
                              : "text-emerald-700 dark:text-emerald-400"
                          }`}
                        >
                          {days === null
                            ? "No Expiry"
                            : days < 0
                            ? `${Math.abs(days)} days OVERDUE`
                            : days === 0
                            ? "Due Today"
                            : `${days} days remaining`}
                        </div>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        </>
      ) : null}
    </div>
  );
};
