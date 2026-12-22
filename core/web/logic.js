export const LOG_CAP = 200_000;
const STATE_WORDS = {
    queued: "Queued",
    planning: "Planning",
    waiting_for_you: "Needs you",
    running: "Running",
    checking: "Checking",
    done: "Done",
    failed: "Failed",
    cancelled: "Cancelled",
};
export function stateLabel(state) {
    return STATE_WORDS[state] ?? "Unknown";
}
export function stateClass(state) {
    return state in STATE_WORDS ? `s-${state}` : "s-unknown";
}
function pct(w) {
    if (!w || typeof w.used_percent !== "number" || !Number.isFinite(w.used_percent))
        return null;
    return `${Math.round(Math.min(100, Math.max(0, w.used_percent)))}%`;
}
export function limitText(limit) {
    if (!limit || typeof limit !== "object")
        return "unknown";
    if (limit.kind === "unlimited")
        return "no limit (local)";
    if (limit.kind !== "known")
        return "unknown";
    const parts = [];
    const five = pct(limit.five_hour);
    const seven = pct(limit.seven_day);
    if (five)
        parts.push(`5h ${five}`);
    if (seven)
        parts.push(`7d ${seven}`);
    if (parts.length === 0)
        return "unknown";
    return parts.join(" · ") + (limit.stale ? " (old)" : "");
}
export function limitFraction(limit) {
    if (!limit || limit.kind !== "known")
        return null;
    const w = limit.five_hour ?? limit.seven_day;
    if (!w || !Number.isFinite(w.used_percent))
        return null;
    return Math.min(100, Math.max(0, w.used_percent)) / 100;
}
export function appendLog(current, more) {
    const all = current + more;
    return all.length > LOG_CAP ? all.slice(all.length - LOG_CAP) : all;
}
export function classifyFailure(status) {
    if (status === 401)
        return "wrong-token";
    if (status === 403)
        return "refused";
    if (status === 0)
        return "offline";
    return "server";
}
export function ageText(then, now) {
    const s = Math.max(0, Math.round(now - then));
    if (s < 60)
        return "just now";
    if (s < 3600)
        return `${Math.floor(s / 60)} min ago`;
    if (s < 86400)
        return `${Math.floor(s / 3600)} h ago`;
    return `${Math.floor(s / 86400)} d ago`;
}
export function sortTasks(tasks) {
    const rank = (t) => (t.state === "waiting_for_you" ? 0 : 1);
    return [...tasks].sort((a, b) => rank(a) - rank(b) || b.id - a.id);
}
