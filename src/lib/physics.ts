/**
 * Real spring, momentum, and soft-boundary physics for draggable UI surfaces.
 *
 * Principles enforced:
 * - Soft rubber-band boundaries instead of hard linear stops at edges.
 * - Velocity-tracked momentum projection on pointer release.
 * - Critically damped harmonic springs (zero janky overshoot unless configured).
 * - Automatic degradation under `prefers-reduced-motion: reduce`.
 */

export interface SpringConfig {
  stiffness: number;
  damping: number;
  mass?: number;
  restDelta?: number;
  restSpeed?: number;
}

/** Crisp, authoritative military-instrument spring presets */
export const SPRING_DRAWER: SpringConfig = {
  stiffness: 420,
  damping: 38,
  mass: 1,
  restDelta: 0.4,
  restSpeed: 2,
};

export const SPRING_SNAP: SpringConfig = {
  stiffness: 500,
  damping: 40,
  mass: 0.9,
  restDelta: 0.35,
  restSpeed: 2,
};

export function prefersReducedMotion(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return false;
  }
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/**
 * Logarithmic-asymptotic rubber-band resistance curve (iOS / Apple physics).
 * As `distance` beyond an edge grows, output asymptotically approaches `dimension`
 * rather than hitting a harsh wall.
 */
export function rubberBand(
  distance: number,
  dimension: number,
  elasticity = 0.55
): number {
  if (dimension <= 0) return 0;
  const sign = distance < 0 ? -1 : 1;
  const abs = Math.abs(distance);
  const damped = (abs * elasticity * dimension) / (dimension + elasticity * abs);
  return sign * damped;
}

/**
 * Projects final resting offset given current release velocity (px/sec)
 * using exponential deceleration (default mirrors iOS UIScrollView normal decay).
 */
export function projectMomentum(
  velocityPxPerSec: number,
  decelerationRate = 0.994
): number {
  const velocityPerMs = velocityPxPerSec / 1000;
  return (velocityPerMs * decelerationRate) / (1 - decelerationRate);
}

/**
 * Tracks smoothed pointer velocity (px/sec) over a short sliding window (~80ms)
 * so flick gestures feel natural and responsive even on high-refresh displays.
 */
export class VelocityTracker {
  private samples: Array<{ value: number; time: number }> = [];

  reset(initialValue: number, now = performance.now()): void {
    this.samples = [{ value: initialValue, time: now }];
  }

  add(value: number, now = performance.now()): void {
    this.samples.push({ value, time: now });
    const cutoff = now - 90;
    while (this.samples.length > 2 && this.samples[0].time < cutoff) {
      this.samples.shift();
    }
  }

  getVelocity(): number {
    if (this.samples.length < 2) return 0;
    const first = this.samples[0];
    const last = this.samples[this.samples.length - 1];
    const dt = (last.time - first.time) / 1000;
    if (dt <= 0.001) return 0;
    return (last.value - first.value) / dt;
  }
}

/**
 * Runs a real damped harmonic spring animation from `from` to `to` with initial
 * `velocity` (px/sec). Returns a cancel function.
 */
export function animateSpring(opts: {
  from: number;
  to: number;
  velocity?: number;
  config?: SpringConfig;
  onUpdate: (value: number) => void;
  onComplete?: () => void;
}): () => void {
  const {
    from,
    to,
    velocity: initialVelocity = 0,
    config = SPRING_DRAWER,
    onUpdate,
    onComplete,
  } = opts;

  if (prefersReducedMotion() || Math.abs(to - from) < 0.25) {
    onUpdate(to);
    onComplete?.();
    return () => {};
  }

  const stiffness = config.stiffness;
  const damping = config.damping;
  const mass = config.mass ?? 1;
  const restDelta = config.restDelta ?? 0.4;
  const restSpeed = config.restSpeed ?? 2;

  let x = from;
  let v = initialVelocity;
  let lastTime = performance.now();
  let rafId = 0;
  let cancelled = false;

  const step = (now: number) => {
    if (cancelled) return;
    // Clamp dt to prevent numerical explosion after tab switches
    const dt = Math.min(0.032, Math.max(0.001, (now - lastTime) / 1000));
    lastTime = now;

    // Semi-implicit Euler integration in 2 sub-steps for high-stiffness stability
    const subDt = dt / 2;
    for (let i = 0; i < 2; i++) {
      const displacement = x - to;
      const springForce = -stiffness * displacement;
      const dampingForce = -damping * v;
      const accel = (springForce + dampingForce) / mass;
      v += accel * subDt;
      x += v * subDt;
    }

    const done = Math.abs(to - x) <= restDelta && Math.abs(v) <= restSpeed;
    if (done) {
      onUpdate(to);
      onComplete?.();
      return;
    }

    onUpdate(x);
    rafId = window.requestAnimationFrame(step);
  };

  rafId = window.requestAnimationFrame(step);
  return () => {
    cancelled = true;
    window.cancelAnimationFrame(rafId);
  };
}
