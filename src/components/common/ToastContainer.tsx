import React, { useCallback, useRef } from "react";
import { AlertTriangle, CheckCircle2, Info, RotateCcw, X, XCircle } from "lucide-react";
import { useApp, type ToastMessage } from "../../context/AppContext";
import {
  animateSpring,
  projectMomentum,
  rubberBand,
  SPRING_SNAP,
  VelocityTracker,
} from "../../lib/physics";

const SwipeableToast: React.FC<{
  toast: ToastMessage;
  onDismiss: (id: string) => void;
}> = ({ toast, onDismiss }) => {
  const cardRef = useRef<HTMLDivElement>(null);
  const offsetRef = useRef(0);
  const cancelRef = useRef<(() => void) | null>(null);
  const velocityRef = useRef(new VelocityTracker());
  const dragRef = useRef<{ active: boolean; pointerId: number; startX: number }>({
    active: false,
    pointerId: -1,
    startX: 0,
  });

  const applyX = useCallback((x: number) => {
    offsetRef.current = x;
    const el = cardRef.current;
    if (!el) return;
    el.style.transform = `translate3d(${x.toFixed(1)}px, 0, 0)`;
    el.style.opacity = `${Math.max(0.15, 1 - Math.max(0, x) / 260)}`;
  }, []);

  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if ((e.target as HTMLElement).closest("button")) return;
    if (e.button !== 0) return;
    cancelRef.current?.();
    e.currentTarget.setPointerCapture(e.pointerId);
    dragRef.current = { active: true, pointerId: e.pointerId, startX: e.clientX };
    velocityRef.current.reset(0);
  };

  const onPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragRef.current.active || e.pointerId !== dragRef.current.pointerId) return;
    const raw = e.clientX - dragRef.current.startX;
    // Soft rubber-band resistance if dragging left; free swipe right to dismiss
    const x = raw < 0 ? rubberBand(raw, 72, 0.45) : raw;
    velocityRef.current.add(x);
    applyX(x);
  };

  const onPointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragRef.current.active || e.pointerId !== dragRef.current.pointerId) return;
    dragRef.current.active = false;
    const velocity = velocityRef.current.getVelocity();
    const projected = offsetRef.current + projectMomentum(velocity, 0.988);

    if (projected > 120 || velocity > 650) {
      cancelRef.current = animateSpring({
        from: offsetRef.current,
        to: 380,
        velocity: Math.max(velocity, 450),
        config: { stiffness: 460, damping: 40, restDelta: 4, restSpeed: 20 },
        onUpdate: applyX,
        onComplete: () => onDismiss(toast.id),
      });
    } else {
      cancelRef.current = animateSpring({
        from: offsetRef.current,
        to: 0,
        velocity,
        config: SPRING_SNAP,
        onUpdate: applyX,
      });
    }
  };

  const accentBar =
    toast.type === "success"
      ? "bg-signal-ok-dot"
      : toast.type === "error"
      ? "bg-signal-danger-text"
      : toast.type === "warning"
      ? "bg-signal-warn-text"
      : "bg-accent-bar";

  const iconCls =
    toast.type === "success"
      ? "text-signal-ok-text"
      : toast.type === "error"
      ? "text-signal-danger-text"
      : toast.type === "warning"
      ? "text-signal-warn-text"
      : "text-accent-text";

  const Icon =
    toast.type === "success"
      ? CheckCircle2
      : toast.type === "error"
      ? XCircle
      : toast.type === "warning"
      ? AlertTriangle
      : Info;

  return (
    <div
      ref={cardRef}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={onPointerUp}
      className="animate-popover-in squircle-mid pointer-events-auto relative flex cursor-grab touch-pan-y select-none items-start gap-3 overflow-hidden border border-line-strong bg-surface-elevated p-3.5 pl-4 active:cursor-grabbing"
      style={{ boxShadow: "var(--shadow-popover)" }}
    >
      <span className={`absolute bottom-2 left-1.5 top-2 w-1 rounded-full ${accentBar}`} />
      <Icon className={`mt-0.5 h-4 w-4 shrink-0 ${iconCls}`} />
      <div className="min-w-0 flex-1">
        <div className="text-sm font-semibold leading-snug text-ink-primary">{toast.title}</div>
        {toast.message && (
          <div className="mt-0.5 text-xs leading-relaxed text-ink-secondary">{toast.message}</div>
        )}
      </div>
      <div className="flex shrink-0 items-center gap-1.5">
        {toast.action && (
          <button
            type="button"
            onClick={() => {
              toast.action?.onClick();
              onDismiss(toast.id);
            }}
            className="squircle-inner inline-flex items-center gap-1 border border-accent-soft-border bg-accent-soft px-2.5 py-1 text-xs font-semibold text-accent-text transition hover:brightness-110 active:scale-[0.97]"
          >
            <RotateCcw className="h-3 w-3" />
            {toast.action.label}
          </button>
        )}
        <button
          type="button"
          onClick={() => onDismiss(toast.id)}
          className="btn-ghost p-1"
          aria-label="Dismiss notification"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>
    </div>
  );
};

export const ToastContainer: React.FC = () => {
  const { toasts, removeToast } = useApp();
  if (toasts.length === 0) return null;

  return (
    <div
      className="pointer-events-none fixed bottom-5 right-5 z-[100] flex w-[390px] max-w-[calc(100vw-2rem)] flex-col gap-2.5"
      aria-live="polite"
    >
      {toasts.map((t) => (
        <SwipeableToast key={t.id} toast={t} onDismiss={removeToast} />
      ))}
    </div>
  );
};
