import React from "react";
import {
  Bar,
  BarChart,
  CartesianGrid,
  Cell,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import { formatCategory, formatStatus } from "../../lib/format";
import type { DashboardAnalyticsDto } from "../../types/models";

interface RelationalChartsProps {
  analytics: DashboardAnalyticsDto;
  onDrilldown: (filter: {
    siteId?: string | null;
    category?: string | null;
    status?: string | null;
  }) => void;
}

const CHART_COLORS = ["#286c71", "#538f94", "#4b657d", "#7999a7", "#38576a", "#698684"];

const STATUS_COLORS: Record<string, string> = {
  in_vault: "#327975",
  checked_out: "#557697",
  in_repair: "#996b30",
  in_transit: "#567d86",
  temp_transferred: "#7288a0",
  retired: "#64748b",
};

/**
 * Interactive SVG Relational State Flow Diagram:
 * Storage Sites -> Asset Categories -> Live Status / Custody / Repair States
 * Clicking any node drills directly into the filtered Asset Inventory table.
 */
export const RelationalFlowDiagram: React.FC<RelationalChartsProps> = ({
  analytics,
  onDrilldown,
}) => {
  const siteNodes = analytics.by_site.slice(0, 6);
  const categoryNodes = analytics.by_category.slice(0, 6);
  const statusNodes = [
    { key: "in_vault", label: "In Vault (Ready)", count: analytics.in_vault },
    { key: "checked_out", label: "Checked Out", count: analytics.checked_out },
    { key: "in_repair", label: "Armorer Bench", count: analytics.in_repair },
    {
      key: "temp_transferred",
      label: "Transit / Temp",
      count: analytics.in_transit_or_temp,
    },
    { key: "retired", label: "Retired", count: analytics.retired },
  ].filter((s) => s.count > 0 || s.key === "in_vault");

  const width = 920;
  const height = 300;
  const colX = [24, 345, 670];
  const nodeW = 220;

  const layoutColumn = <T extends { count: number }>(items: T[]) => {
    const safeCount = Math.max(items.length, 1);
    const gap = 12;
    const totalAvail = height - 48;
    const nodeH = Math.min(44, Math.max(26, (totalAvail - gap * (safeCount - 1)) / safeCount));
    const startY = 38 + Math.max(0, (totalAvail - (nodeH * safeCount + gap * (safeCount - 1))) / 2);
    return items.map((item, idx) => ({
      item,
      y: startY + idx * (nodeH + gap),
      h: nodeH,
      cy: startY + idx * (nodeH + gap) + nodeH / 2,
    }));
  };

  const laidSites = layoutColumn(siteNodes);
  const laidCats = layoutColumn(categoryNodes);
  const laidStatuses = layoutColumn(statusNodes);

  // Build visual flow links between columns from relational_flows or fallback proportional flows
  const siteToCatFlows = analytics.relational_flows.filter(
    (f) => f.source_type === "site" && f.target_type === "category"
  );
  const catToStatusFlows = analytics.relational_flows.filter(
    (f) => f.source_type === "category" && f.target_type === "status"
  );

  const curvePath = (x1: number, y1: number, x2: number, y2: number) => {
    const mx = (x1 + x2) / 2;
    return `M ${x1} ${y1} C ${mx} ${y1}, ${mx} ${y2}, ${x2} ${y2}`;
  };

  const maxFlow = Math.max(1, analytics.total_assets);

  return (
    <div className="card p-5">
      <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
        <div>
          <h3 className="text-base font-semibold text-slate-900 dark:text-white">
            Interactive Relational State Flow
          </h3>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            Click any Storage Site, Category, or Live Status node to filter your inventory instantly.
          </p>
        </div>
        <span className="rounded-full bg-slate-100 px-3 py-1 text-xs font-semibold text-slate-700 dark:bg-slate-800 dark:text-slate-300">
          {analytics.total_assets} Total Tracked Assets
        </span>
      </div>

      <div className="overflow-x-auto">
        <svg
          viewBox={`0 0 ${width} ${height}`}
          className="h-[300px] w-full min-w-[760px] select-none"
          role="img"
          aria-label="Relational Asset Flow Diagram from Sites to Categories to Live Status"
        >
          {/* Column Headings */}
          <text x={colX[0]} y={20} className="fill-slate-500 text-xs font-semibold">
            1. Storage Sites
          </text>
          <text x={colX[1]} y={20} className="fill-slate-500 text-xs font-semibold">
            2. Asset Categories
          </text>
          <text x={colX[2]} y={20} className="fill-slate-500 text-xs font-semibold">
            3. Live Custody / Vault State
          </text>

          {/* Curved edges: Site -> Category */}
          {siteToCatFlows.length > 0
            ? siteToCatFlows.map((edge, idx) => {
                const src = laidSites.find((s) => s.item.label === edge.source_label);
                const dst = laidCats.find(
                  (c) =>
                    c.item.label === edge.target_label ||
                    formatCategory(c.item.label) === edge.target_label
                );
                if (!src || !dst) return null;
                const sw = Math.max(2, Math.min(14, (edge.count / maxFlow) * 28));
                return (
                  <path
                    key={`sc-${idx}`}
                    d={curvePath(colX[0] + nodeW, src.cy, colX[1], dst.cy)}
                    fill="none"
                    stroke="#0F2942"
                    strokeOpacity={0.22}
                    strokeWidth={sw}
                  />
                );
              })
            : laidSites.flatMap((src, sIdx) =>
                laidCats.map((dst, cIdx) => (
                  <path
                    key={`sc-fb-${sIdx}-${cIdx}`}
                    d={curvePath(colX[0] + nodeW, src.cy, colX[1], dst.cy)}
                    fill="none"
                    stroke="#0F2942"
                    strokeOpacity={0.14}
                    strokeWidth={Math.max(1.5, Math.min(8, (dst.item.count / maxFlow) * 14))}
                  />
                ))
              )}

          {/* Curved edges: Category -> Status */}
          {catToStatusFlows.length > 0
            ? catToStatusFlows.map((edge, idx) => {
                const src = laidCats.find(
                  (c) =>
                    c.item.label === edge.source_label ||
                    formatCategory(c.item.label) === edge.source_label
                );
                const dst = laidStatuses.find(
                  (st) => st.item.key === edge.status || st.item.key === edge.target_label
                );
                if (!src || !dst) return null;
                const sw = Math.max(2, Math.min(14, (edge.count / maxFlow) * 28));
                return (
                  <path
                    key={`cs-${idx}`}
                    d={curvePath(colX[1] + nodeW, src.cy, colX[2], dst.cy)}
                    fill="none"
                    stroke={STATUS_COLORS[dst.item.key] ?? "#64748B"}
                    strokeOpacity={0.35}
                    strokeWidth={sw}
                  />
                );
              })
            : laidCats.flatMap((src, cIdx) =>
                laidStatuses.map((dst, stIdx) => (
                  <path
                    key={`cs-fb-${cIdx}-${stIdx}`}
                    d={curvePath(colX[1] + nodeW, src.cy, colX[2], dst.cy)}
                    fill="none"
                    stroke={STATUS_COLORS[dst.item.key] ?? "#64748B"}
                    strokeOpacity={0.22}
                    strokeWidth={Math.max(1.5, Math.min(8, (dst.item.count / maxFlow) * 14))}
                  />
                ))
              )}

          {/* Site Nodes */}
          {laidSites.map((n, idx) => (
            <g
              key={`site-${idx}`}
              className="cursor-pointer transition hover:opacity-85"
              onClick={() => onDrilldown({ siteId: n.item.id })}
            >
              <rect
                x={colX[0]}
                y={n.y}
                width={nodeW}
                height={n.h}
                rx={8}
                fill="#0F2942"
              />
              <text
                x={colX[0] + 12}
                y={n.cy + 4}
                className="fill-white text-[12px] font-semibold"
              >
                {n.item.label.length > 22 ? `${n.item.label.slice(0, 21)}…` : n.item.label}
              </text>
              <text
                x={colX[0] + nodeW - 12}
                y={n.cy + 4}
                textAnchor="end"
                className="fill-amber-300 text-[12px] font-semibold"
              >
                {n.item.count}
              </text>
            </g>
          ))}

          {/* Category Nodes */}
          {laidCats.map((n, idx) => (
            <g
              key={`cat-${idx}`}
              className="cursor-pointer transition hover:opacity-85"
              onClick={() => onDrilldown({ category: n.item.id ?? n.item.label })}
            >
              <rect
                x={colX[1]}
                y={n.y}
                width={nodeW}
                height={n.h}
                rx={8}
                fill="#1E3A5F"
              />
              <text
                x={colX[1] + 12}
                y={n.cy + 4}
                className="fill-white text-[12px] font-semibold"
              >
                {formatCategory(n.item.label).slice(0, 21)}
              </text>
              <text
                x={colX[1] + nodeW - 12}
                y={n.cy + 4}
                textAnchor="end"
                className="fill-amber-300 text-[12px] font-semibold"
              >
                {n.item.count}
              </text>
            </g>
          ))}

          {/* Status Nodes */}
          {laidStatuses.map((n, idx) => (
            <g
              key={`st-${idx}`}
              className="cursor-pointer transition hover:opacity-85"
              onClick={() => onDrilldown({ status: n.item.key })}
            >
              <rect
                x={colX[2]}
                y={n.y}
                width={nodeW}
                height={n.h}
                rx={8}
                fill={STATUS_COLORS[n.item.key] ?? "#334155"}
              />
              <text
                x={colX[2] + 12}
                y={n.cy + 4}
                className="fill-white text-[12px] font-semibold"
              >
                {formatStatus(n.item.key)}
              </text>
              <text
                x={colX[2] + nodeW - 12}
                y={n.cy + 4}
                textAnchor="end"
                className="fill-white text-[12px] font-semibold"
              >
                {n.item.count}
              </text>
            </g>
          ))}
        </svg>
      </div>
    </div>
  );
};

export const RelationalCharts: React.FC<RelationalChartsProps> = ({
  analytics,
  onDrilldown,
}) => {
  const caliberData = analytics.by_caliber.slice(0, 8);
  const makerData = analytics.by_manufacturer.slice(0, 8);

  return (
    <div className="space-y-6">
      <RelationalFlowDiagram analytics={analytics} onDrilldown={onDrilldown} />

      <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
        {/* Top Calibers Bar Chart */}
        <div className="card p-5">
          <h3 className="text-sm font-semibold text-slate-900 dark:text-white">
            Inventory Breakdown by Caliber / Gauge
          </h3>
          <p className="mb-4 text-xs text-slate-500">Top calibers across selected storage sites</p>
          {caliberData.length === 0 ? (
            <div className="py-12 text-center text-xs text-slate-400">
              No caliber data recorded yet.
            </div>
          ) : (
            <div className="h-64 w-full">
              <ResponsiveContainer width="100%" height="100%">
                <BarChart data={caliberData} layout="vertical" margin={{ left: 12, right: 16 }}>
                  <CartesianGrid strokeDasharray="3 3" opacity={0.25} />
                  <XAxis type="number" allowDecimals={false} tick={{ fontSize: 11 }} />
                  <YAxis
                    type="category"
                    dataKey="label"
                    width={115}
                    tick={{ fontSize: 11 }}
                  />
                  <Tooltip />
                  <Bar dataKey="count" name="Assets" radius={[0, 6, 6, 0]}>
                    {caliberData.map((_, i) => (
                      <Cell key={i} fill={CHART_COLORS[i % CHART_COLORS.length]} />
                    ))}
                  </Bar>
                </BarChart>
              </ResponsiveContainer>
            </div>
          )}
        </div>

        {/* Top Manufacturers Bar Chart */}
        <div className="card p-5">
          <h3 className="text-sm font-semibold text-slate-900 dark:text-white">
            Inventory Breakdown by Manufacturer
          </h3>
          <p className="mb-4 text-xs text-slate-500">Top makes across selected storage sites</p>
          {makerData.length === 0 ? (
            <div className="py-12 text-center text-xs text-slate-400">
              No manufacturer data recorded yet.
            </div>
          ) : (
            <div className="h-64 w-full">
              <ResponsiveContainer width="100%" height="100%">
                <BarChart data={makerData} layout="vertical" margin={{ left: 12, right: 16 }}>
                  <CartesianGrid strokeDasharray="3 3" opacity={0.25} />
                  <XAxis type="number" allowDecimals={false} tick={{ fontSize: 11 }} />
                  <YAxis
                    type="category"
                    dataKey="label"
                    width={115}
                    tick={{ fontSize: 11 }}
                  />
                  <Tooltip />
                  <Bar dataKey="count" name="Assets" radius={[0, 6, 6, 0]}>
                    {makerData.map((_, i) => (
                      <Cell key={i} fill={CHART_COLORS[(i + 1) % CHART_COLORS.length]} />
                    ))}
                  </Bar>
                </BarChart>
              </ResponsiveContainer>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
