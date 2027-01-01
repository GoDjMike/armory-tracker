import React, { useEffect, useMemo, useRef, useState } from "react";
import { Check, ChevronDown, Plus, Search, X } from "lucide-react";

export interface SearchableOption {
  value: string;
  label: string;
  sublabel?: string;
  searchExtra?: string;
}

interface SearchableSelectProps {
  id?: string;
  options: SearchableOption[];
  value: string | null;
  onChange: (value: string | null, option?: SearchableOption) => void;
  placeholder?: string;
  emptyText?: string;
  allowClear?: boolean;
  onAddCustom?: (typedQuery: string) => Promise<void> | void;
  addCustomLabel?: string;
  disabled?: boolean;
}

export const SearchableSelect: React.FC<SearchableSelectProps> = ({
  id,
  options,
  value,
  onChange,
  placeholder = "Search or choose...",
  emptyText = "No matching entries found.",
  allowClear = true,
  onAddCustom,
  addCustomLabel = "Add custom entry",
  disabled = false,
}) => {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const containerRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  const selected = useMemo(
    () => options.find((o) => o.value === value) ?? null,
    [options, value]
  );

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return options.slice(0, 80);
    return options
      .filter((o) => {
        const hay = `${o.label} ${o.sublabel ?? ""} ${o.searchExtra ?? ""}`.toLowerCase();
        return hay.includes(q);
      })
      .slice(0, 80);
  }, [options, query]);

  useEffect(() => {
    if (!open) return;
    const onDocClick = (e: MouseEvent) => {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    document.addEventListener("mousedown", onDocClick);
    return () => document.removeEventListener("mousedown", onDocClick);
  }, [open]);

  useEffect(() => {
    if (open) {
      window.setTimeout(() => inputRef.current?.focus(), 20);
    } else {
      setQuery("");
    }
  }, [open]);

  return (
    <div ref={containerRef} className="relative" onKeyDown={(e) => {
      if (open && e.key === "Escape") { e.stopPropagation(); setOpen(false); }
    }}>
      <button
        type="button"
        id={id}
        aria-expanded={open}
        disabled={disabled}
        onClick={() => setOpen((o) => !o)}
        className="input-field flex items-center justify-between gap-2 text-left disabled:opacity-50"
      >
        <span className={selected ? "truncate text-slate-900 dark:text-slate-100" : "truncate text-slate-400"}>
          {selected ? selected.label : placeholder}
        </span>
        <div className="flex shrink-0 items-center gap-1">
          {allowClear && selected && !disabled && (
            <span
              role="button"
              tabIndex={0}
              onClick={(e) => {
                e.stopPropagation();
                onChange(null, undefined);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.stopPropagation();
                  onChange(null, undefined);
                }
              }}
              className="rounded p-0.5 text-slate-400 hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-slate-800"
              aria-label="Clear selection"
            >
              <X className="h-3.5 w-3.5" />
            </span>
          )}
          <ChevronDown className="h-4 w-4 text-slate-400" />
        </div>
      </button>

      {open && (
        <div className="absolute left-0 right-0 z-40 mt-1 overflow-hidden rounded-lg border border-slate-200 bg-white shadow-xl dark:border-slate-700 dark:bg-slate-900">
          <div className="flex items-center gap-2 border-b border-slate-200 px-3 py-2 dark:border-slate-800">
            <Search className="h-4 w-4 text-slate-400" />
            <input
              ref={inputRef}
              aria-label="Search options"
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  if (filtered.length) {
                    onChange(filtered[0].value, filtered[0]);
                    setOpen(false);
                  }
                }
              }}
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Type to search..."
              className="w-full bg-transparent text-sm text-slate-900 outline-none placeholder:text-slate-400 dark:text-slate-100"
            />
          </div>
          <div className="max-h-60 overflow-y-auto p-1">
            {filtered.length === 0 ? (
              <div className="px-3 py-4 text-center text-xs text-slate-500">{emptyText}</div>
            ) : (
              filtered.map((opt) => {
                const isSel = opt.value === value;
                return (
                  <button
                    key={opt.value}
                    type="button"
                    onClick={() => {
                      onChange(opt.value, opt);
                      setOpen(false);
                    }}
                    className={`flex w-full items-center justify-between gap-2 rounded-md px-3 py-2 text-left text-sm transition ${
                      isSel
                        ? "bg-mo-navy/10 font-semibold text-mo-navy dark:bg-mo-gold/20 dark:text-mo-gold-light"
                        : "text-slate-800 hover:bg-slate-100 dark:text-slate-200 dark:hover:bg-slate-800"
                    }`}
                  >
                    <div className="min-w-0">
                      <div className="truncate">{opt.label}</div>
                      {opt.sublabel && (
                        <div className="truncate text-xs text-slate-500 dark:text-slate-400">
                          {opt.sublabel}
                        </div>
                      )}
                    </div>
                    {isSel && <Check className="h-4 w-4 shrink-0" />}
                  </button>
                );
              })
            )}
          </div>
          {onAddCustom && (
            <div className="border-t border-slate-200 bg-slate-50 p-1.5 dark:border-slate-800 dark:bg-slate-950">
              <button
                type="button"
                onClick={async () => {
                  const q = query.trim();
                  setOpen(false);
                  await onAddCustom(q);
                }}
                className="flex w-full items-center justify-center gap-1.5 rounded-md bg-mo-gold-pale px-3 py-2 text-xs font-semibold text-amber-950 transition hover:bg-amber-200 dark:bg-amber-950/60 dark:text-amber-200 dark:hover:bg-amber-900/60"
              >
                <Plus className="h-3.5 w-3.5" />
                {query.trim()
                  ? `${addCustomLabel}: "${query.trim()}"`
                  : `+ ${addCustomLabel}`}
              </button>
            </div>
          )}
        </div>
      )}
    </div>
  );
};
