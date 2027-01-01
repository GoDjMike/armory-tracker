import React, { createContext, useCallback, useContext, useRef, useState } from "react";

interface TooltipGroupContextValue {
  isWarm: () => boolean;
  markOpened: () => void;
  markClosed: () => void;
}

const TooltipGroupContext = createContext<TooltipGroupContextValue | null>(null);

/**
 * Emil Kowalski Tip #3: "Don't delay subsequent tooltips."
 * First hover waits 420ms to avoid accidental noise; moving to an adjacent
 * control within 500ms opens its tooltip immediately with 0ms delay.
 */
export const TooltipProvider: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const lastClosedAtRef = useRef<number>(0);
  const openCountRef = useRef<number>(0);

  const isWarm = useCallback(() => {
    return openCountRef.current > 0 || Date.now() - lastClosedAtRef.current < 500;
  }, []);

  const markOpened = useCallback(() => {
    openCountRef.current += 1;
  }, []);

  const markClosed = useCallback(() => {
    openCountRef.current = Math.max(0, openCountRef.current - 1);
    lastClosedAtRef.current = Date.now();
  }, []);

  return (
    <TooltipGroupContext.Provider value={{ isWarm, markOpened, markClosed }}>
      {children}
    </TooltipGroupContext.Provider>
  );
};

interface TooltipProps {
  label: string;
  shortcut?: string;
  side?: "bottom" | "top";
  children: React.ReactElement;
}

export const Tooltip: React.FC<TooltipProps> = ({
  label,
  shortcut,
  side = "bottom",
  children,
}) => {
  const group = useContext(TooltipGroupContext);
  const [visible, setVisible] = useState(false);
  const [instant, setInstant] = useState(false);
  const timerRef = useRef<number | null>(null);

  const show = () => {
    if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    const warm = group?.isWarm() ?? false;
    setInstant(warm);
    if (warm) {
      setVisible(true);
      group?.markOpened();
    } else {
      timerRef.current = window.setTimeout(() => {
        setVisible(true);
        group?.markOpened();
      }, 420);
    }
  };

  const hide = () => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
    if (visible) {
      setVisible(false);
      group?.markClosed();
    }
  };

  return (
    <span
      className="relative inline-flex"
      onMouseEnter={show}
      onMouseLeave={hide}
      onFocus={show}
      onBlur={hide}
    >
      {children}
      {visible && (
        <span
          role="tooltip"
          className={`pointer-events-none absolute left-1/2 z-[80] -translate-x-1/2 whitespace-nowrap rounded-inner border border-line-strong bg-surface-elevated px-2.5 py-1 text-xs font-medium text-ink-primary ${
            side === "bottom" ? "top-full mt-2 origin-top" : "bottom-full mb-2 origin-bottom"
          } ${instant ? "" : "animate-tooltip-in"}`}
          style={{ boxShadow: "var(--shadow-popover)" }}
        >
          <span>{label}</span>
          {shortcut && (
            <kbd className="ml-2 rounded border border-line-subtle bg-surface-sunken px-1 py-0.5 font-mono text-[10px] text-ink-muted">
              {shortcut}
            </kbd>
          )}
        </span>
      )}
    </span>
  );
};
