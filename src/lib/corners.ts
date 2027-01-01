/**
 * Lisse-inspired continuous smooth corner & concentric radius geometry (`corne.rs`).
 *
 * Ensures nested elements maintain mathematically concentric radii:
 *   R_inner = max(minRadius, R_outer - padding)
 * and applies native `corner-shape: squircle` with clean fallback.
 */

export const RADIUS_SCALE = {
  outer: 14,
  mid: 10,
  inner: 6,
  drawer: 18,
} as const;

export function concentricRadius(
  outerRadiusPx: number,
  paddingPx: number,
  minRadiusPx = 4
): number {
  return Math.max(minRadiusPx, Math.round(outerRadiusPx - paddingPx));
}

export function squircleStyle(
  radiusPx: number
): React.CSSProperties & { cornerShape?: string } {
  return {
    borderRadius: `${radiusPx}px`,
    cornerShape: "squircle",
  };
}

/**
 * Generates an SVG path for a continuous smoothed superellipse (Figma/Lisse style)
 * for custom SVG surfaces such as relational flow nodes or printable badges.
 */
export function buildSmoothRectPath(
  width: number,
  height: number,
  radius: number,
  smoothing = 0.6
): string {
  const r = Math.min(radius, width / 2, height / 2);
  const s = Math.max(0, Math.min(1, smoothing));
  // Control point pull factor calibrated to approximate Lisse/Figma G2 shoulder continuity
  const k = r * (0.55228475 + 0.14 * s);
  const p = Math.min(r * (1 + 0.35 * s), Math.min(width, height) / 2);

  return [
    `M ${p} 0`,
    `L ${width - p} 0`,
    `C ${width - p + k} 0, ${width} ${p - k}, ${width} ${p}`,
    `L ${width} ${height - p}`,
    `C ${width} ${height - p + k}, ${width - p + k} ${height}, ${width - p} ${height}`,
    `L ${p} ${height}`,
    `C ${p - k} ${height}, 0 ${height - p + k}, 0 ${height - p}`,
    `L 0 ${p}`,
    `C 0 ${p - k}, ${p - k} 0, ${p} 0`,
    "Z",
  ].join(" ");
}
