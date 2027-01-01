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
  placeholder = "Search or choose…",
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
    <div
      ref={containerRef}
      className="relative"
      onKeyDown={(e) => {
        if (open && e.key === "Escape") {
          e.stopPropagation();
          setOpen(false);
        }
      }}
    >
      <button
        type="button"
        id={id}
        aria-expanded={open}
        disabled={disabled}
        onClick={() => setOpen((o) => !o)}
        className="input-field flex items-center justify-between gap-2 text-left disabled:opacity-50"
      >
        <span className={selected ? "truncate text-ink-primary" : "truncate text-ink-muted"}>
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
              className="rounded p-0.5 text-ink-muted hover:bg-surface-hover hover:text-ink-primary"
              aria-label="Clear selection"
            >
              <X className="h-3.5 w-3.5" />
            </span>
          )}
          <ChevronDown className="h-4 w-4 text-ink-muted" />
        </div>
      </button>

      {open && (
        <div
          className="animate-popover-in squircle-mid absolute left-0 right-0 z-40 mt-1.5 origin-top overflow-hidden border border-line-strong bg-surface-elevated"
          style={{ boxShadow: "var(--shadow-popover)" }}
        >
          <div className="flex items-center gap-2 border-b border-line-subtle bg-surface-sunken px-3 py-2">
            <Search className="h-4 w-4 text-ink-muted" />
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
              placeholder="Type to search…"
              className="w-full bg-transparent text-sm text-ink-primary outline-none placeholder:text-ink-muted"
            />
          </div>
          <div className="max-h-60 overflow-y-auto p-1">
            {filtered.length === 0 ? (
              <div className="px-3 py-4 text-center text-xs text-ink-muted">{emptyText}</div>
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
                    className={`squircle-inner flex w-full items-center justify-between gap-2 px-3 py-2 text-left text-sm transition-colors ${
                      isSel
                        ? "bg-accent-soft font-semibold text-accent-text"
                        : "text-ink-primary hover:bg-surface-hover"
                    }`}
                  >
                    <div className="min-w-0">
                      <div className="truncate">{opt.label}</div>
                      {opt.sublabel && (
                        <div className="truncate text-xs text-ink-muted">{opt.sublabel}</div>
                      )}
                    </div>
                    {isSel && <Check className="h-4 w-4 shrink-0" />}
                  </button>
                );
              })
            )}
          </div>
          {onAddCustom && (
            <div className="border-t border-line-subtle bg-surface-sunken p-1.5">
              <button
                type="button"
                onClick={async () => {
                  const q = query.trim();
                  setOpen(false);
                  await onAddCustom(q);
                }}
                className="squircle-inner flex w-full items-center justify-center gap-1.5 border border-accent-soft-border bg-accent-soft px-3 py-2 text-xs font-semibold text-accent-text transition hover:brightness-105 active:scale-[0.98]"
              >
                <Plus className="h-3.5 w-3.5" />
                {query.trim() ? `${addCustomLabel}: "${query.trim()}"` : addCustomLabel}
              </button>
            </div>
          )}
        </div>
      )}
    </div>
  );
};
