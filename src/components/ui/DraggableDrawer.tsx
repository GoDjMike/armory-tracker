import React, { useCallback, useEffect, useRef, useState } from "react";
import {
  animateSpring,
  prefersReducedMotion,
  projectMomentum,
  rubberBand,
  SPRING_DRAWER,
  VelocityTracker,
} from "../../lib/physics";

interface DraggableDrawerProps {
  open: boolean;
  onClose: () => void;
  ariaLabel: string;
  maxWidthClass?: string;
  children: React.ReactNode;
}

/**
 * Physics-driven side drawer.
 * - Opens via damped harmonic spring (never linear slide).
 * - Dragging right tracks pointer 1:1 and uses velocity + momentum projection to dismiss.
 * - Dragging left beyond the resting edge meets a soft rubber-band boundary rather than a hard stop.
 */
export const DraggableDrawer: React.FC<DraggableDrawerProps> = ({
  open,
  onClose,
  ariaLabel,
  maxWidthClass = "max-w-4xl",
  children,
}) => {
  const panelRef = useRef<HTMLDivElement>(null);
  const offsetRef = useRef(0);
  const cancelSpringRef = useRef<(() => void) | null>(null);
  const velocityRef = useRef(new VelocityTracker());
  const dragStateRef = useRef<{
    active: boolean;
    pointerId: number;
    startX: number;
  }>({ active: false, pointerId: -1, startX: 0 });

  const [dragging, setDragging] = useState(false);

  const applyTransform = useCallback((x: number) => {
    offsetRef.current = x;
    const panel = panelRef.current;
    if (!panel) return;
    panel.style.transform = `translate3d(${x.toFixed(2)}px, 0, 0)`;
  }, []);

  // Spring-in when mounted/opened
  useEffect(() => {
    if (!open) return;
    const panel = panelRef.current;
    if (!panel) return;
    cancelSpringRef.current?.();

    if (prefersReducedMotion()) {
      applyTransform(0);
      return;
    }

    const startOffset = 56;
    applyTransform(startOffset);
    cancelSpringRef.current = animateSpring({
      from: startOffset,
      to: 0,
      velocity: -260,
      config: { stiffness: 520, damping: 42, mass: 0.9, restDelta: 0.35, restSpeed: 2 },
      onUpdate: applyTransform,
    });

    return () => {
      cancelSpringRef.current?.();
    };
  }, [open, applyTransform]);

  const springDismiss = useCallback(
    (initialVelocity = 400) => {
      const panel = panelRef.current;
      const target = (panel?.offsetWidth || 640) + 24;
      cancelSpringRef.current?.();
      cancelSpringRef.current = animateSpring({
        from: offsetRef.current,
        to: target,
        velocity: Math.max(initialVelocity, 350),
        config: { stiffness: 460, damping: 42, mass: 1, restDelta: 4, restSpeed: 20 },
        onUpdate: applyTransform,
        onComplete: onClose,
      });
    },
    [applyTransform, onClose]
  );

  const onRailPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    cancelSpringRef.current?.();
    e.currentTarget.setPointerCapture(e.pointerId);
    dragStateRef.current = {
      active: true,
      pointerId: e.pointerId,
      startX: e.clientX,
    };
    velocityRef.current.reset(0);
    setDragging(true);
  };

  const onRailPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragStateRef.current.active || e.pointerId !== dragStateRef.current.pointerId) return;
    const rawDelta = e.clientX - dragStateRef.current.startX;
    const panelWidth = panelRef.current?.offsetWidth || 640;

    // Soft rubber-band boundary when pulling left past resting edge (0px)
    const clamped =
      rawDelta < 0 ? rubberBand(rawDelta, Math.min(panelWidth * 0.22, 120), 0.45) : rawDelta;

    velocityRef.current.add(clamped);
    applyTransform(clamped);
  };

  const onRailPointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragStateRef.current.active || e.pointerId !== dragStateRef.current.pointerId) return;
    dragStateRef.current.active = false;
    setDragging(false);

    const velocity = velocityRef.current.getVelocity();
    const currentX = offsetRef.current;
    const panelWidth = panelRef.current?.offsetWidth || 640;
    const projected = currentX + projectMomentum(velocity, 0.99);

    if (projected > panelWidth * 0.34 || (velocity > 750 && currentX > 24)) {
      springDismiss(velocity);
    } else {
      cancelSpringRef.current?.();
      cancelSpringRef.current = animateSpring({
        from: currentX,
        to: 0,
        velocity,
        config: SPRING_DRAWER,
        onUpdate: applyTransform,
      });
    }
  };

  if (!open) return null;

  return (
    <div
      className="animate-scrim-in fixed inset-0 z-40 flex justify-end"
      style={{ backgroundColor: "var(--surface-scrim)" }}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) springDismiss(500);
      }}
      role="dialog"
      aria-modal="true"
      aria-label={ariaLabel}
    >
      <div
        ref={panelRef}
        className={`squircle-drawer flex h-full w-full overflow-hidden border-l border-line-strong bg-surface-elevated will-change-transform ${maxWidthClass}`}
        style={{ boxShadow: "var(--shadow-drawer)" }}
      >
        {/* Tactile Physics Drag-Rail Handle (Fitts' Law grab target + soft boundary feedback) */}
        <div
          onPointerDown={onRailPointerDown}
          onPointerMove={onRailPointerMove}
          onPointerUp={onRailPointerUp}
          onPointerCancel={onRailPointerUp}
          title="Drag right to dismiss"
          className={`group flex w-6 shrink-0 touch-none select-none items-center justify-center border-r border-line-subtle bg-surface-raised transition-colors ${
            dragging ? "cursor-grabbing bg-surface-hover" : "cursor-grab hover:bg-surface-hover"
          }`}
        >
          <div
            className={`h-11 w-1 rounded-full transition-all duration-150 ${
              dragging
                ? "h-14 bg-accent-bar"
                : "bg-line-strong group-hover:h-12 group-hover:bg-accent-text"
            }`}
          />
        </div>

        {/* Main Drawer Content */}
        <div className="flex min-w-0 flex-1 flex-col overflow-hidden">{children}</div>
      </div>
    </div>
  );
};
