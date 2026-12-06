// Turns the raw connection state and error text into a headline a person can
// read and act on. The technical text is never the headline: it stays
// available on demand and in the Diagnostics tab.
import type { Translations } from "./translations";

export type LinkStatus = "idle" | "connecting" | "connected" | "error";

/** Reason of the last failed attempt, as far as the error text tells. */
export type Problem = "unreachable" | "not-paired" | "unknown";

export interface LinkView {
  label: string;
  /** What to do about it; `null` when nothing is wrong. */
  hint: string | null;
  /** The technical error, shown on demand. */
  detail: string | null;
}

const NONE = new Set(["", "cancelled"]);

/**
 * Error strings come from `ui/src-tauri/src/app.rs` (`connect <address>: …`,
 * `no paired …`) and from `CoreError` / `TransportError` in `crates/`. Only
 * their stable parts are matched, never the platform text that follows.
 */
export function classifyProblem(raw: string): Problem {
  const text = raw.trim().toLowerCase();
  if (text.includes("no paired sennheiser") || text.includes("device not found")) {
    return "not-paired";
  }
  if (
    text === "timeout" ||
    text.includes("no reply from the headset") ||
    text.startsWith("connect ") ||
    text.includes("transport i/o failed") ||
    text.includes("rfcomm service not found")
  ) {
    return "unreachable";
  }
  return "unknown";
}

export function describeLink(status: LinkStatus, rawError: string, t: Translations): LinkView {
  switch (status) {
    case "connected":
      return { label: t.connected, hint: null, detail: null };
    case "connecting":
      return { label: t.connecting, hint: null, detail: null };
    case "idle":
      return { label: t.disconnected, hint: null, detail: null };
    case "error":
      break;
  }

  const raw = rawError.trim();
  // An error without a reason (or a cancelled request) gets a neutral text.
  if (NONE.has(raw.toLowerCase())) {
    return { label: t.connectFailed, hint: t.detailsInLog, detail: raw || null };
  }

  switch (classifyProblem(raw)) {
    case "unreachable":
      return { label: t.cantReach, hint: t.cantReachHint, detail: raw };
    case "not-paired":
      return { label: t.notPaired, hint: t.notPairedHint, detail: raw };
    case "unknown":
      // Rejected commands and the like are already readable; show them as is.
      return { label: raw, hint: t.detailsInLog, detail: raw };
  }
}
