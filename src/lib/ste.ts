/**
 * Postel's Law + ASD-100 Simplified Technical English (STE) message formatter.
 *
 * Rules:
 * - Short, direct sentences in active voice.
 * - No internal stack traces, SQLite error codes, or raw Rust enum noise.
 * - Always tell the user what happened and what action to take next.
 */

const STE_REWRITES: Array<{ match: RegExp; ste: string }> = [
  {
    match: /UNIQUE constraint failed.*serial_number/i,
    ste: "This serial number already exists in the armory. Check the number or search Inventory to open the existing record.",
  },
  {
    match: /UNIQUE constraint failed.*asset_tag/i,
    ste: "This asset tag is already in use. Enter a different tag or leave it blank to assign one automatically.",
  },
  {
    match: /UNIQUE constraint failed.*barcode/i,
    ste: "This barcode is already assigned to another item. Enter a different barcode or leave it blank.",
  },
  {
    match: /row_version|optimistic|modified by another|stale/i,
    ste: "Another user updated this record while you had it open. Refresh the record, check the changes, and try again.",
  },
  {
    match: /Authentication required|Invalid credentials|Unauthorized/i,
    ste: "The username, password, or Quick PIN does not match. Check your entry and try again.",
  },
  {
    match: /Permission denied|Forbidden|Admin required/i,
    ste: "Your account does not have permission for this action. Ask a System Administrator to complete it.",
  },
  {
    match: /database is locked|SQLITE_BUSY/i,
    ste: "The local database is busy with another task. Your entries are safe. Wait a moment and retry.",
  },
  {
    match: /NetworkError|Failed to fetch|ECONNREFUSED|timeout/i,
    ste: "Could not reach the sync server. Your local changes are safe. Check the network connection and retry.",
  },
  {
    match: /not found|No such/i,
    ste: "That record was not found. It may have been moved or retired. Refresh the list to view current items.",
  },
];

export function formatSteError(rawMessage: string): string {
  const cleaned = rawMessage
    .replace(/^(AppError|Error|TauriError):\s*/i, "")
    .replace(/\s+/g, " ")
    .trim();

  if (!cleaned) {
    return "The action did not finish. Your work is safe. Try again.";
  }

  for (const rule of STE_REWRITES) {
    if (rule.match.test(cleaned)) {
      return rule.ste;
    }
  }

  // Strip trailing technical punctuation clutter and ensure sentence ends cleanly
  const concise = cleaned.length > 220 ? `${cleaned.slice(0, 217)}…` : cleaned;
  return /[.!?…]$/.test(concise) ? concise : `${concise}.`;
}
