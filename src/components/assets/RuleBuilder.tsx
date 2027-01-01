import React from "react";
import { FolderPlus, Plus, Trash2 } from "lucide-react";
import { ASSET_CATEGORIES, ASSET_CONDITIONS, ASSET_STATUSES } from "../../lib/format";
import type {
  CaliberDto,
  FilterCondition,
  FilterRuleGroup,
  FilterRuleNode,
  JsonValue,
  ManufacturerDto,
  SiteDto,
} from "../../types/models";
import { isFilterGroup } from "../../types/models";

interface RuleFieldDef {
  field: string;
  label: string;
  kind: "select" | "number" | "text" | "boolean";
  options?: { value: string; label: string }[];
}

interface RuleBuilderProps {
  value: FilterRuleGroup;
  onChange: (next: FilterRuleGroup) => void;
  sites: SiteDto[];
  calibers?: CaliberDto[];
  manufacturers?: ManufacturerDto[];
  compact?: boolean;
}

const OPERATORS_BY_KIND: Record<
  RuleFieldDef["kind"],
  { cmp: FilterCondition["cmp"]; label: string }[]
> = {
  select: [
    { cmp: "eq", label: "is" },
    { cmp: "neq", label: "is not" },
    { cmp: "in", label: "is any of (multi)" },
    { cmp: "not_in", label: "is none of (multi)" },
  ],
  number: [
    { cmp: "gt", label: "is greater than (>)" },
    { cmp: "gte", label: "is at least (≥)" },
    { cmp: "lt", label: "is less than (<)" },
    { cmp: "lte", label: "is at most (≤)" },
    { cmp: "eq", label: "equals (=)" },
  ],
  text: [
    { cmp: "contains", label: "contains" },
    { cmp: "eq", label: "equals exactly" },
    { cmp: "neq", label: "does not equal" },
    { cmp: "not_null", label: "has a value" },
    { cmp: "is_null", label: "is blank" },
  ],
  boolean: [{ cmp: "eq", label: "is" }],
};

export function createEmptyRuleGroup(): FilterRuleGroup {
  return {
    op: "AND",
    rules: [
      {
        field: "category",
        cmp: "eq",
        value: "rifle",
      },
    ],
  };
}

export const RuleBuilder: React.FC<RuleBuilderProps> = ({
  value,
  onChange,
  sites,
  calibers = [],
  manufacturers = [],
  compact = false,
}) => {
  const fields: RuleFieldDef[] = [
    { field: "category", label: "Asset Category", kind: "select", options: ASSET_CATEGORIES },
    {
      field: "site_id",
      label: "Storage Site",
      kind: "select",
      options: sites.map((s) => ({ value: s.id, label: `${s.name} (${s.code})` })),
    },
    { field: "status", label: "Status", kind: "select", options: ASSET_STATUSES },
    { field: "condition", label: "Condition", kind: "select", options: ASSET_CONDITIONS },
    { field: "barrel_length_in", label: "Barrel Length (inches)", kind: "number" },
    { field: "round_count", label: "Total Round Count", kind: "number" },
    {
      field: "caliber_name",
      label: "Caliber / Gauge",
      kind: calibers.length > 0 ? "select" : "text",
      options: calibers.map((c) => ({ value: c.name, label: c.name })),
    },
    {
      field: "manufacturer_name",
      label: "Manufacturer / Make",
      kind: manufacturers.length > 0 ? "select" : "text",
      options: manufacturers.map((m) => ({ value: m.name, label: m.name })),
    },
    { field: "model", label: "Model", kind: "text" },
    { field: "subcategory", label: "Subcategory / Platform", kind: "text" },
    { field: "nfa_regulated", label: "NFA Regulated", kind: "boolean" },
    { field: "acquisition_cost", label: "Acquisition Cost ($)", kind: "number" },
  ];

  const getFieldDef = (fieldName: string): RuleFieldDef =>
    fields.find((f) => f.field === fieldName) ?? fields[0];

  const renderGroup = (
    group: FilterRuleGroup,
    updateGroup: (g: FilterRuleGroup) => void,
    onDeleteGroup?: () => void,
    depth = 0
  ) => {
    const updateRuleAt = (idx: number, nextNode: FilterRuleNode) => {
      const copy = [...group.rules];
      copy[idx] = nextNode;
      updateGroup({ ...group, rules: copy });
    };

    const removeRuleAt = (idx: number) => {
      updateGroup({ ...group, rules: group.rules.filter((_, i) => i !== idx) });
    };

    const addCondition = () => {
      updateGroup({
        ...group,
        rules: [
          ...group.rules,
          { field: "barrel_length_in", cmp: "gt", value: 9 },
        ],
      });
    };

    const addNestedGroup = () => {
      updateGroup({
        ...group,
        rules: [
          ...group.rules,
          {
            op: group.op === "AND" ? "OR" : "AND",
            rules: [{ field: "site_id", cmp: "eq", value: sites[0]?.id ?? "" }],
          },
        ],
      });
    };

    return (
      <div
        className={`rounded-xl border ${
          depth === 0
            ? "border-slate-200 bg-slate-50/80 dark:border-slate-700 dark:bg-slate-900/70"
            : "border-mo-navy/25 bg-white dark:border-mo-gold/30 dark:bg-slate-950/60"
        } ${compact ? "p-3" : "p-4"} space-y-3`}
      >
        {/* Group Header */}
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <span className="text-xs font-semibold text-slate-500">
              Match
            </span>
            <div className="inline-flex overflow-hidden rounded-lg border border-slate-300 bg-white dark:border-slate-700 dark:bg-slate-900">
              <button
                type="button"
                onClick={() => updateGroup({ ...group, op: "AND" })}
                className={`px-3 py-1 text-xs font-semibold transition ${
                  group.op === "AND"
                    ? "bg-mo-navy text-white dark:bg-mo-gold dark:text-slate-950"
                    : "text-slate-600 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800"
                }`}
              >
                ALL Rules (AND)
              </button>
              <button
                type="button"
                onClick={() => updateGroup({ ...group, op: "OR" })}
                className={`px-3 py-1 text-xs font-semibold transition ${
                  group.op === "OR"
                    ? "bg-mo-navy text-white dark:bg-mo-gold dark:text-slate-950"
                    : "text-slate-600 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800"
                }`}
              >
                ANY Rule (OR)
              </button>
            </div>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={addCondition}
              className="btn-secondary btn-sm"
            >
              <Plus className="h-3.5 w-3.5" />
              Add Condition
            </button>
            {depth < 2 && (
              <button
                type="button"
                onClick={addNestedGroup}
                className="btn-secondary btn-sm"
              >
                <FolderPlus className="h-3.5 w-3.5" />
                Add Sub-Group
              </button>
            )}
            {onDeleteGroup && (
              <button
                type="button"
                onClick={onDeleteGroup}
                className="rounded-lg p-1.5 text-red-600 hover:bg-red-50 dark:hover:bg-red-950"
                title="Remove rule group"
              >
                <Trash2 className="h-4 w-4" />
              </button>
            )}
          </div>
        </div>

        {/* Rules List */}
        {group.rules.length === 0 ? (
          <p className="py-2 text-xs italic text-slate-500">
            No conditions yet. Click "Add Condition" to filter assets by any property.
          </p>
        ) : (
          <div className="space-y-2.5">
            {group.rules.map((node, idx) => {
              if (isFilterGroup(node)) {
                return (
                  <div key={idx}>
                    {renderGroup(
                      node,
                      (updated) => updateRuleAt(idx, updated),
                      () => removeRuleAt(idx),
                      depth + 1
                    )}
                  </div>
                );
              }

              const fDef = getFieldDef(node.field);
              const ops = OPERATORS_BY_KIND[fDef.kind];
              const isMulti = node.cmp === "in" || node.cmp === "not_in";
              const isNullOp = node.cmp === "is_null" || node.cmp === "not_null";

              return (
                <div
                  key={idx}
                  className="grid grid-cols-1 items-start gap-2 rounded-lg border border-slate-200 bg-white p-2.5 dark:border-slate-800 dark:bg-slate-900 md:grid-cols-12"
                >
                  {/* Field */}
                  <div className="md:col-span-4">
                    <select
                      className="input-field py-1.5 text-xs"
                      value={node.field}
                      onChange={(e) => {
                        const nextDef = getFieldDef(e.target.value);
                        const nextOp = OPERATORS_BY_KIND[nextDef.kind][0].cmp;
                        let defaultVal: JsonValue = "";
                        if (nextDef.kind === "number") defaultVal = 0;
                        else if (nextDef.kind === "boolean") defaultVal = true;
                        else if (nextDef.options && nextDef.options.length > 0)
                          defaultVal = nextDef.options[0].value;
                        updateRuleAt(idx, {
                          field: nextDef.field,
                          cmp: nextOp,
                          value: defaultVal,
                        });
                      }}
                    >
                      {fields.map((f) => (
                        <option key={f.field} value={f.field}>
                          {f.label}
                        </option>
                      ))}
                    </select>
                  </div>

                  {/* Operator */}
                  <div className="md:col-span-3">
                    <select
                      className="input-field py-1.5 text-xs"
                      value={node.cmp}
                      onChange={(e) => {
                        const nextCmp = e.target.value as FilterCondition["cmp"];
                        let nextVal = node.value;
                        if (nextCmp === "in" || nextCmp === "not_in") {
                          nextVal = Array.isArray(node.value)
                            ? node.value
                            : node.value
                            ? [node.value]
                            : [];
                        } else if (Array.isArray(node.value)) {
                          nextVal = node.value[0] ?? "";
                        }
                        updateRuleAt(idx, { ...node, cmp: nextCmp, value: nextVal });
                      }}
                    >
                      {ops.map((o) => (
                        <option key={o.cmp} value={o.cmp}>
                          {o.label}
                        </option>
                      ))}
                    </select>
                  </div>

                  {/* Value */}
                  <div className="md:col-span-4">
                    {isNullOp ? (
                      <div className="py-1.5 text-xs italic text-slate-400">
                        (No value needed)
                      </div>
                    ) : fDef.kind === "boolean" ? (
                      <select
                        className="input-field py-1.5 text-xs"
                        value={String(Boolean(node.value))}
                        onChange={(e) =>
                          updateRuleAt(idx, { ...node, value: e.target.value === "true" })
                        }
                      >
                        <option value="true">Yes (True)</option>
                        <option value="false">No (False)</option>
                      </select>
                    ) : fDef.kind === "number" ? (
                      <input
                        type="number"
                        step="any"
                        className="input-field py-1.5 text-xs"
                        value={typeof node.value === "number" ? node.value : Number(node.value ?? 0)}
                        onChange={(e) =>
                          updateRuleAt(idx, {
                            ...node,
                            value: e.target.value === "" ? 0 : Number(e.target.value),
                          })
                        }
                      />
                    ) : fDef.kind === "select" && fDef.options ? (
                      isMulti ? (
                        <div className="flex max-h-28 flex-wrap gap-1 overflow-y-auto rounded-lg border border-slate-200 p-1.5 dark:border-slate-700">
                          {fDef.options.map((opt) => {
                            const arr = Array.isArray(node.value)
                              ? (node.value as string[])
                              : [];
                            const checked = arr.includes(opt.value);
                            return (
                              <button
                                key={opt.value}
                                type="button"
                                onClick={() => {
                                  const next = checked
                                    ? arr.filter((v) => v !== opt.value)
                                    : [...arr, opt.value];
                                  updateRuleAt(idx, { ...node, value: next });
                                }}
                                className={`rounded px-2 py-0.5 text-xs font-semibold transition ${
                                  checked
                                    ? "bg-mo-navy text-white dark:bg-mo-gold dark:text-slate-950"
                                    : "bg-slate-100 text-slate-700 hover:bg-slate-200 dark:bg-slate-800 dark:text-slate-300"
                                }`}
                              >
                                {opt.label}
                              </button>
                            );
                          })}
                        </div>
                      ) : (
                        <select
                          className="input-field py-1.5 text-xs"
                          value={typeof node.value === "string" ? node.value : ""}
                          onChange={(e) =>
                            updateRuleAt(idx, { ...node, value: e.target.value })
                          }
                        >
                          <option value="">Choose value...</option>
                          {fDef.options.map((opt) => (
                            <option key={opt.value} value={opt.value}>
                              {opt.label}
                            </option>
                          ))}
                        </select>
                      )
                    ) : (
                      <input
                        type="text"
                        className="input-field py-1.5 text-xs"
                        placeholder="Enter text..."
                        value={typeof node.value === "string" ? node.value : String(node.value ?? "")}
                        onChange={(e) =>
                          updateRuleAt(idx, { ...node, value: e.target.value })
                        }
                      />
                    )}
                  </div>

                  {/* Delete */}
                  <div className="flex justify-end md:col-span-1">
                    <button
                      type="button"
                      onClick={() => removeRuleAt(idx)}
                      className="rounded-lg p-1.5 text-slate-400 hover:bg-red-50 hover:text-red-600 dark:hover:bg-red-950"
                      aria-label="Remove condition"
                    >
                      <Trash2 className="h-4 w-4" />
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>
    );
  };

  return <div>{renderGroup(value, onChange)}</div>;
};
