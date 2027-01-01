import fs from "node:fs";
import path from "node:path";

/**
 * Automated Design System Enforcement Script (Armory Tracker — 01 Carbon & Field Olive)
 * Fails CI / local audit if legacy Missouri tokens, cold Tailwind dark-slate surfaces,
 * neon cyan/teal dark accents, or missing accessibility/token invariants slip back in.
 */

const SRC_DIR = path.resolve("src");
const CSS_FILE = path.resolve("src/index.css");

const FORBIDDEN_PATTERNS = [
  {
    name: "Legacy Missouri color token (mo-navy / mo-gold / mo-slate)",
    regex: /\b(?:bg|text|border|ring|from|to|via|divide)-mo-(?:navy|gold|slate)[a-z0-9/-]*/g,
  },
  {
    name: "Cold dark Tailwind slate surface/border (use surface-* / line-* semantic tokens)",
    regex: /\bdark:(?:bg|border|divide|hover:bg)-slate-[0-9/]+/g,
  },
  {
    name: "Raw dark slate background (use bg-surface-sidebar or bg-surface-sunken)",
    regex: /\bbg-slate-(?:950|900|800)\b/g,
  },
  {
    name: "Neon dark teal accent (use accent-fill / accent-text tokens)",
    regex: /\bdark:(?:bg|text|border)-teal-(?:200|300|400)\b/g,
  },
  {
    name: "Hardcoded legacy navy/mint hex values",
    regex: /#(?:0F2942|1e3343|77c7bd|1E3A5F)/gi,
  },
  {
    name: "Low-contrast dark-on-dark pairing (bg-surface-sidebar + text-accent-text in light mode)",
    regex: /bg-surface-sidebar[^\n"']*text-accent-text|text-accent-text[^\n"']*bg-surface-sidebar/g,
  },
];

function walk(dir) {
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) out.push(...walk(full));
    else if (/\.(?:tsx|ts|css)$/.test(entry.name)) out.push(full);
  }
  return out;
}

const violations = [];
const files = walk(SRC_DIR);

for (const file of files) {
  const rel = path.relative(process.cwd(), file);
  const lines = fs.readFileSync(file, "utf8").split(/\r?\n/);
  lines.forEach((line, idx) => {
    for (const rule of FORBIDDEN_PATTERNS) {
      const matches = line.match(rule.regex);
      if (matches) {
        violations.push(`${rel}:${idx + 1} [${rule.name}] -> ${matches.join(", ")}`);
      }
    }
  });
}

// Verify core CSS invariants in src/index.css
const css = fs.readFileSync(CSS_FILE, "utf8");
const REQUIRED_CSS = [
  "--surface-canvas:",
  "--surface-raised:",
  "--surface-elevated:",
  "--accent-fill:",
  "corner-shape: squircle",
  "@media (prefers-reduced-motion: reduce)",
];

for (const needle of REQUIRED_CSS) {
  if (!css.includes(needle)) {
    violations.push(`src/index.css [Missing required design-system invariant] -> ${needle}`);
  }
}

if (violations.length > 0) {
  console.error(`\nDesign Audit FAILED with ${violations.length} violation(s):\n`);
  for (const v of violations) console.error(`  - ${v}`);
  process.exit(1);
}

console.log(
  `Design Audit PASSED across ${files.length} source files (0 violations; Carbon & Field Olive tokens, Lisse squircles, and reduced-motion verified).`
);
