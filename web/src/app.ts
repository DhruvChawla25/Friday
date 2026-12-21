// Friday web dashboard. All server text goes in with textContent, never innerHTML.
import {
  type Agent, type Approval, type Task,
  ageText, appendLog, classifyFailure, limitFraction, limitText, sortTasks, stateClass, stateLabel,
  type Failure,
} from "./logic.js";

const KEY = "friday-token";
const $ = <T extends HTMLElement>(id: string): T => {
  const el = document.getElementById(id);
  if (!el) throw new Error(`missing #${id}`);
  return el as T;
};

class ApiError extends Error {
  constructor(public status: number) {
    super(`HTTP ${status}`);
  }
}

let token = localStorage.getItem(KEY) ?? "";
let selected: number | null = null;
let logText = "";
let logNext = 0;
let tasks: Task[] = [];
let timers: number[] = [];
let shown: Record<string, string> = {};

/** True when `data` differs from what `id` already shows. Rebuilding an unchanged
 * list would drop keyboard focus and swallow a tap that is in progress. */
function changed(id: string, data: unknown): boolean {
  const key = JSON.stringify(data);
  if (shown[id] === key) return false;
  shown[id] = key;
  return true;
}

async function api<T>(path: string, method = "GET", body?: unknown): Promise<T> {
  const headers: Record<string, string> = { Authorization: `Bearer ${token}` };
  if (body !== undefined) headers["Content-Type"] = "application/json";
  let res: Response;
  try {
    res = await fetch(path, {
      method,
      headers,
      body: body === undefined ? undefined : JSON.stringify(body),
      cache: "no-store",
      credentials: "omit",
    });
  } catch {
    throw new ApiError(0);
  }
  if (!res.ok) throw new ApiError(res.status);
  return (await res.json()) as T;
}

function el(tag: string, cls?: string, text?: string): HTMLElement {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function show(view: "login" | "main") {
  $("login").hidden = view !== "login";
  $("main").hidden = view !== "main";
}

function banner(f: Failure | null) {
  const b = $("banner");
  const msg: Record<Failure, string> = {
    "wrong-token": "The token was not accepted. Enter it again.",
    offline: "Cannot reach Friday. Showing nothing new until it is back.",
    refused: "Friday refused this address. Open the dashboard by the Tailscale address.",
    server: "Friday answered with an error. Retrying.",
  };
  b.hidden = f === null;
  b.textContent = f ? msg[f] : "";
  b.dataset["kind"] = f ?? "";
}

function handleFailure(e: unknown) {
  const f = classifyFailure(e instanceof ApiError ? e.status : 0);
  if (f === "wrong-token") {
    logout("The token was not accepted. Enter it again.");
    return;
  }
  banner(f);
}

function logout(message = "") {
  localStorage.removeItem(KEY);
  token = "";
  timers.forEach((t) => clearInterval(t));
  timers = [];
  tasks = [];
  selected = null;
  logText = "";
  shown = {};
  $("login-error").textContent = message;
  show("login");
  $<HTMLInputElement>("token").focus();
}

function renderTasks() {
  const now = Date.now() / 1000;
  if (!changed("tasks", [selected, tasks, tasks.map((t) => ageText(t.updated, now))])) return;
  const list = $("task-list");
  list.replaceChildren();
  $("task-empty").hidden = tasks.length > 0;
  for (const t of sortTasks(tasks)) {
    const li = el("li");
    const btn = el("button", "task" + (t.id === selected ? " selected" : "")) as HTMLButtonElement;
    btn.type = "button";
    btn.setAttribute("aria-pressed", String(t.id === selected));
    btn.append(el("span", `pill ${stateClass(t.state)}`, stateLabel(t.state)));
    btn.append(el("span", "task-text", t.request));
    btn.append(el("span", "task-meta", `#${t.id} · ${t.agent ?? "no agent yet"} · ${ageText(t.updated, now)}`));
    btn.addEventListener("click", () => select(t.id));
    li.append(btn);
    list.append(li);
  }
}

function renderLog() {
  const pre = $("log");
  const atEnd = pre.scrollHeight - pre.scrollTop - pre.clientHeight < 40;
  const text = logText || (selected === null ? "Pick a task to see its output." : "No output yet.");
  if (pre.textContent !== text) pre.textContent = text; // keeps a text selection alive
  if (atEnd) pre.scrollTop = pre.scrollHeight;
  const t = tasks.find((x) => x.id === selected);
  $("log-title").textContent = t ? `Task #${t.id}` : "Live log";
  const result = $("result");
  result.hidden = !t?.result;
  result.textContent = t?.result ?? "";
  const cancel = $<HTMLButtonElement>("cancel");
  cancel.hidden = !t || ["done", "failed", "cancelled"].includes(t.state);
  const start = $<HTMLButtonElement>("start");
  start.hidden = !t || t.state !== "queued";
}

function select(id: number) {
  selected = id;
  logText = "";
  logNext = 0;
  renderTasks();
  renderLog();
  void pollLog();
}

function renderApprovals(list: Approval[]) {
  if (!changed("approvals", list)) return;
  const box = $("approval-list");
  box.replaceChildren();
  $("approval-empty").hidden = list.length > 0;
  $("approval-count").textContent = list.length ? String(list.length) : "";
  for (const a of list) {
    const card = el("li", "approval");
    card.append(el("div", "approval-kind", `${a.kind} · task #${a.task_id}`));
    card.append(el("div", "approval-detail", a.detail));
    const row = el("div", "row");
    for (const [decision, label] of [["approve", "Approve"], ["reject", "Reject"]] as const) {
      const b = el("button", decision === "approve" ? "primary" : "danger", label) as HTMLButtonElement;
      b.type = "button";
      b.addEventListener("click", async () => {
        b.disabled = true;
        try {
          await api(`/tasks/${a.task_id}/${decision}`, "POST");
          await refresh();
        } catch (e) {
          handleFailure(e);
        } finally {
          b.disabled = false;
        }
      });
      row.append(b);
    }
    card.append(row);
    box.append(card);
  }
}

function renderAgents(list: Agent[]) {
  if (!changed("agents", list)) return;
  const box = $("agent-list");
  box.replaceChildren();
  for (const a of list) {
    const li = el("li", "agent" + (a.installed ? "" : " missing"));
    li.append(el("div", "agent-name", a.name));
    li.append(el("div", "agent-limit", a.installed ? limitText(a.limit) : "not installed"));
    const frac = a.installed ? limitFraction(a.limit) : null;
    if (frac !== null) {
      // No bar at all when the number is unknown: an empty bar would read as 0%.
      const bar = el("div", "bar");
      bar.setAttribute("aria-hidden", "true");
      const fill = el("div", "fill" + (frac >= 0.8 ? " hot" : ""));
      fill.style.width = `${Math.round(frac * 100)}%`;
      bar.append(fill);
      li.append(bar);
    }
    box.append(li);
  }
}

async function refresh() {
  try {
    const [t, ap, ag] = await Promise.all([
      api<Task[]>("/tasks"),
      api<Approval[]>("/approvals"),
      api<Agent[]>("/status"),
    ]);
    tasks = t;
    banner(null);
    renderTasks();
    renderApprovals(ap);
    renderAgents(ag);
    renderLog();
    $("updated").textContent = `Updated ${new Date().toLocaleTimeString()}`;
  } catch (e) {
    handleFailure(e);
  }
}

async function pollLog() {
  const id = selected;
  if (id === null) return;
  try {
    const r = await api<{ text: string; next: number }>(`/tasks/${id}/log?from=${logNext}`);
    if (id !== selected) return;
    if (r.text) logText = appendLog(logText, r.text);
    logNext = r.next;
    renderLog();
  } catch {
    // The list refresh shows the failure; keep the old log on screen.
  }
}

function start() {
  show("main");
  void refresh();
  timers.push(window.setInterval(() => void refresh(), 4000));
  timers.push(window.setInterval(() => void pollLog(), 1500));
}

$("login-form").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const input = $<HTMLInputElement>("token");
  const candidate = input.value.trim();
  if (!candidate) return;
  token = candidate;
  try {
    await api("/tasks");
  } catch (e) {
    token = "";
    const f = classifyFailure(e instanceof ApiError ? e.status : 0);
    $("login-error").textContent =
      f === "wrong-token" ? "That token was not accepted."
      : f === "offline" ? "Cannot reach Friday."
      : f === "refused" ? "Friday refused this address. Use the Tailscale address."
      : "Friday answered with an error.";
    return;
  }
  localStorage.setItem(KEY, token);
  input.value = "";
  $("login-error").textContent = "";
  start();
});

$("add-form").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const input = $<HTMLTextAreaElement>("new-task");
  const request = input.value.trim();
  if (!request) return;
  try {
    const t = await api<Task>("/tasks", "POST", { request });
    input.value = "";
    await refresh();
    select(t.id);
  } catch (e) {
    handleFailure(e);
  }
});

// Enter sends, Shift+Enter adds a line (Windows keyboard); Ctrl/Cmd+Enter also sends.
$("new-task").addEventListener("keydown", (ev) => {
  const k = ev as KeyboardEvent;
  if (k.key === "Enter" && !k.shiftKey && !k.isComposing) {
    k.preventDefault();
    $<HTMLFormElement>("add-form").requestSubmit();
  }
});

$("cancel").addEventListener("click", async () => {
  if (selected === null) return;
  try { await api(`/tasks/${selected}/cancel`, "POST"); await refresh(); } catch (e) { handleFailure(e); }
});
$("start").addEventListener("click", async () => {
  if (selected === null) return;
  try { await api(`/tasks/${selected}/start`, "POST"); await refresh(); } catch (e) { handleFailure(e); }
});
$("logout").addEventListener("click", () => logout());

document.addEventListener("keydown", (ev) => {
  const tag = (ev.target as HTMLElement).tagName;
  if (ev.key === "/" && tag !== "TEXTAREA" && tag !== "INPUT") {
    ev.preventDefault();
    $<HTMLTextAreaElement>("new-task").focus();
  }
});

if (token) start();
else show("login");
