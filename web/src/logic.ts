// Friday web dashboard: pure logic (no DOM), so it can be tested with node.

export type Window = { used_percent: number; resets_at: number | null };
export type Limit =
  | { kind: "known"; five_hour: Window | null; seven_day: Window | null; stale: boolean }
  | { kind: "unlimited" }
  | { kind: "unknown" };

export type Task = {
  id: number;
  request: string;
  state: string;
  agent: string | null;
  created: number;
  updated: number;
  result: string | null;
};
export type Approval = { task_id: number; kind: string; detail: string };
export type Agent = {
  id: string;
  name: string;
  installed: boolean;
  headless: boolean;
  limit: Limit;
  cost: string;
};

export const LOG_CAP = 200_000;

/** Short words for the task states. */
const STATE_WORDS: Record<string, string> = {
  queued: "Queued",
  planning: "Planning",
  waiting_for_you: "Needs you",
  running: "Running",
  checking: "Checking",
  done: "Done",
  failed: "Failed",
  cancelled: "Cancelled",
};

export function stateLabel(state: string): string {
  return STATE_WORDS[state] ?? "Unknown";
}

/** Only these become CSS classes; anything else cannot reach the DOM class list. */
export function stateClass(state: string): string {
  return state in STATE_WORDS ? `s-${state}` : "s-unknown";
}

function pct(w: Window | null | undefined): string | null {
  if (!w || typeof w.used_percent !== "number" || !Number.isFinite(w.used_percent)) return null;
  return `${Math.round(Math.min(100, Math.max(0, w.used_percent)))}%`;
}

/** A missing number is "unknown", never 0%. */
export function limitText(limit: Limit | null | undefined): string {
  if (!limit || typeof limit !== "object") return "unknown";
  if (limit.kind === "unlimited") return "no limit (local)";
  if (limit.kind !== "known") return "unknown";
  const parts: string[] = [];
  const five = pct(limit.five_hour);
  const seven = pct(limit.seven_day);
  if (five) parts.push(`5h ${five}`);
  if (seven) parts.push(`7d ${seven}`);
  if (parts.length === 0) return "unknown";
  return parts.join(" · ") + (limit.stale ? " (old)" : "");
}

/** The number for the bar, or null when unknown or unlimited. */
export function limitFraction(limit: Limit | null | undefined): number | null {
  if (!limit || limit.kind !== "known") return null;
  const w = limit.five_hour ?? limit.seven_day;
  if (!w || !Number.isFinite(w.used_percent)) return null;
  return Math.min(100, Math.max(0, w.used_percent)) / 100;
}

/** Keeps the newest LOG_CAP characters. */
export function appendLog(current: string, more: string): string {
  const all = current + more;
  return all.length > LOG_CAP ? all.slice(all.length - LOG_CAP) : all;
}

export type Failure = "wrong-token" | "offline" | "refused" | "server";

/** What a failed call means for the screen. `status` 0 means no answer at all. */
export function classifyFailure(status: number): Failure {
  if (status === 401) return "wrong-token";
  if (status === 403) return "refused";
  if (status === 0) return "offline";
  return "server";
}

export function ageText(then: number, now: number): string {
  const s = Math.max(0, Math.round(now - then));
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
  return `${Math.floor(s / 86400)} d ago`;
}

/** Newest first; tasks that need the user come first. */
export function sortTasks(tasks: Task[]): Task[] {
  const rank = (t: Task) => (t.state === "waiting_for_you" ? 0 : 1);
  return [...tasks].sort((a, b) => rank(a) - rank(b) || b.id - a.id);
}
