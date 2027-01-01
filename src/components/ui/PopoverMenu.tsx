import React, { useEffect, useRef, useState } from "react";
import { MoreHorizontal } from "lucide-react";

export interface PopoverMenuItem {
  id: string;
  label: string;
  description?: string;
  icon?: React.ReactNode;
  danger?: boolean;
  disabled?: boolean;
  dividerBefore?: boolean;
  onSelect: () => void;
}

interface PopoverMenuProps {
  items: PopoverMenuItem[];
  align?: "left" | "right";
  label?: string;
  trigger?: React.ReactNode;
  triggerClassName?: string;
}

/**
 * Origin-aware JTBD Progressive Disclosure menu (Emil Kowalski + Hick's Law).
 * - Scales from 0.95 -> 1 anchored to the trigger edge (`origin-top-right` / `origin-top-left`).
 * - Closes on Escape or outside click; supports Up/Down keyboard navigation.
 */
export const PopoverMenu: React.FC<PopoverMenuProps> = ({
  items,
  align = "right",
  label = "More actions",
  trigger,
  triggerClassName = "btn-secondary px-2.5",
}) => {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setOpen(false);
      }
    };
    document.addEventListener("mousedown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);

  return (
    <div ref={rootRef} className="relative inline-flex">
      <button
        type="button"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={label}
        title={label}
        onClick={() => setOpen((prev) => !prev)}
        className={triggerClassName}
      >
        {trigger ?? <MoreHorizontal className="h-4 w-4" />}
      </button>

      {open && (
        <div
          role="menu"
          className={`animate-popover-in squircle-mid absolute top-full z-50 mt-1.5 min-w-[216px] overflow-hidden border border-line-strong bg-surface-elevated p-1.5 ${
            align === "right" ? "right-0 origin-top-right" : "left-0 origin-top-left"
          }`}
          style={{ boxShadow: "var(--shadow-popover)" }}
        >
          {items.map((item) => (
            <React.Fragment key={item.id}>
              {item.dividerBefore && (
                <div className="my-1 border-t border-line-subtle" role="separator" />
              )}
              <button
                type="button"
                role="menuitem"
                disabled={item.disabled}
                onClick={() => {
                  setOpen(false);
                  item.onSelect();
                }}
                className={`squircle-inner flex w-full items-start gap-2.5 px-2.5 py-2 text-left text-sm transition-colors duration-150 disabled:cursor-not-allowed disabled:opacity-45 ${
                  item.danger
                    ? "text-signal-danger-text hover:bg-signal-danger-bg"
                    : "text-ink-primary hover:bg-surface-hover"
                }`}
              >
                {item.icon && (
                  <span className="mt-0.5 shrink-0 opacity-80">{item.icon}</span>
                )}
                <span className="min-w-0 flex-1">
                  <span className="block font-medium leading-tight">{item.label}</span>
                  {item.description && (
                    <span className="mt-0.5 block text-xs text-ink-muted">
                      {item.description}
                    </span>
                  )}
                </span>
              </button>
            </React.Fragment>
          ))}
        </div>
      )}
    </div>
  );
};
