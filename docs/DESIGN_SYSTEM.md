# Armory Tracker — Design System & UX Principles Specification

**Design Language:** `01 — Carbon & Field Olive` ("Ranger Instrument")
**Aesthetic Direction:** Clean-cut military minimalist. Grounded, reliable, legible in dim vault lighting and bright office desks alike. Zero cold blue-slate glare, zero neon accents.

---

## 1. Core Pillars (Articulation Framework)

1. **Typography (The Voice)**
   - **UI Sans:** `Segoe UI Variable`, `Segoe UI`, `Inter`, system sans-serif with crisp optical tracking (`-0.02em` on page headers).
   - **Technical Mono:** `Cascadia Code`, `Consolas`, `ui-monospace` with `font-variant-numeric: tabular-nums` on every Asset Tag, Serial Number, Caliber, Round Count, Timestamp, and SHA-256 hash.
   - **Section Kickers:** `10.5px–11px` uppercase semibold with `0.08em` tracking (`var(--ink-muted)`), evoking stamped ordnance manifests.

2. **Color & Surface Luminance Ladder (The Mood & Focus)**
   - Dark mode uses **warm-neutral matte carbon** (`#0D0F0E` → `#111412` → `#151816` → `#1B1F1C`) — never Tailwind's cold blue-slate (`#020617`/`#0F172A`).
   - Light mode uses **archival field paper** (`#F5F5F1` canvas, `#FFFFFF` raised sheets, `#ECECE6` recessed wells) paired with a grounded deep olive-charcoal command rail (`#171B18`).
   - Elevation is articulated through **subtle luminance steps + 1px translucent hairlines** (`--border-subtle`) and a whisper-thin top bevel (`--bevel`) in dark mode, never heavy neon outlines.
   - **Primary Accent:** Matte Anodized Field Olive (`#3E5D44` dark / `#2F4F39` light) with bone-white ink (`#F3F6F1`) and muted sage-mineral tag text (`#97B89A` dark / `#2F4F39` light).
   - **Operational Signals (Strictly Functional):**
     - Verified / Ready: Field Sage (`#7CA280` dark / `#3F734E` light)
     - Attention / Warning / In Repair: Ordnance Brass (`#D4A656` dark / `#8C5E14` light)
     - Critical / Overdue / NFA / Quarantined / Destructive: Matte Brick-Crimson (`#D9756E` dark / `#9E2F2A` light)

3. **Lisse Geometry — Continuous & Concentric Corners (`corne.rs`)**
   - Every container uses continuous squircle smoothing (`corner-shape: squircle` on modern Chromium/WebView2, graceful border-radius fallback elsewhere).
   - Nested elements strictly follow concentric corner math: `R_inner = max(4px, R_outer - padding)`:
     - `--radius-outer: 14px` (cards, tables, modals, panels)
     - `--radius-mid: 10px` (buttons, bulk bars, banners, toasts, nested lists)
     - `--radius-inner: 6px` (inputs, selects, chips, nav items, small buttons)
     - `--radius-drawer: 18px` (slide-over drawer leading corners)

4. **Interactivity & Motion (Emil Kowalski + Motion Primitives + Raphael Salaja)**
   - **Tactile press:** Interactive buttons scale down to `0.97` on `:active` (`--duration-instant: 90ms`).
   - **Never animate from `scale(0)`:** Popovers, menus, and modals enter from `scale(0.95)` + `opacity: 0`.
   - **Origin-aware popovers:** Dropdowns and `•••` menus anchor their `transform-origin` to the trigger corner.
   - **Fast, crisp ease-out:** All UI transitions use `cubic-bezier(0.22, 1, 0.36, 1)` (`--ease-out-expo`) and stay under `260ms`.
   - **Zero-delay subsequent tooltips:** `TooltipProvider` enforces a `400ms` initial hover delay, then `0ms` delay when moving across adjacent controls within `500ms`.
   - **Real physics for draggables:** Draggable surfaces (`DraggableDrawer`, swipeable `ToastContainer` cards) use velocity-tracked momentum projection, critically damped springs, and **rubber-band soft boundaries** (`rubberBand()`) rather than hard linear stops.
   - **Reduced motion:** All transitions and physics springs degrade immediately to instant state changes under `prefers-reduced-motion: reduce`.

---

## 2. Enforced UX Laws

- **Hick's Law:** Remove low-priority buttons from primary toolbars; group secondary actions into `•••` menus and break multi-part decisions into focused steps.
- **Fitts' Law:** Minimum `36px` height on desktop controls (`44px+` on mobile touch targets), comfortable spacing between destructive and primary buttons, full-row click affordances.
- **Jakob's Law:** Follow familiar pen-and-paper ledger, manifest, and clipboard conventions; avoid bespoke metaphors where standard patterns excel.
- **Law of Proximity:** Group related fields, specs, and actions inside distinct concentric containers with clear whitespace separation between groups.
- **Miller's Law:** Chunk forms, detail tabs, and summaries into compact 3–6 item groups; keep context visible so users never memorize identifiers between screens.
- **Postel's Law & ASD-100 STE:** Preserve in-progress form drafts automatically (`useDraftStorage`); translate errors through `src/lib/ste.ts` into short, plain Standardized Technical English; provide **Undo, Retry, Restore, or Cancel** actions wherever possible.
- **Tesler's Law:** Lead with essential controls; keep technical internals (SQLite, SHA-256 internals, raw error traces, complex rule ASTs) out of the primary flow until needed.
- **Progressive Disclosure (JTBD):** Tuck secondary options behind intent-driven `•••` menus (`PopoverMenu`), expandable `<details class="disclosure">` sections, and opt-in filter trays.

---

## 3. Enforcement

Run `npm run audit:design` (implemented in `scripts/design-audit.mjs`) before committing UI changes. It fails on:
- Legacy Missouri-branded color tokens (`mo-navy`, `mo-gold`, `mo-slate`)
- Cold Tailwind dark-slate surfaces/borders (`dark:bg-slate-*`, `dark:border-slate-*`, `bg-slate-950`, `bg-slate-900`)
- Electric neon cyan/teal dark accents (`dark:bg-teal-300`, `dark:text-teal-300`, `dark:border-teal-300`)
- Missing reduced-motion rules or missing semantic token declarations
