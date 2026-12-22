import test from "node:test";
import assert from "node:assert/strict";
import {
  limitText, limitFraction, appendLog, LOG_CAP, classifyFailure, stateClass, stateLabel, sortTasks, ageText,
} from "../../core/web/logic.js";

test("unknown limits read unknown, never 0%", () => {
  assert.equal(limitText({ kind: "unknown" }), "unknown");
  assert.equal(limitText(undefined), "unknown");
  assert.equal(limitText({ kind: "known", five_hour: null, seven_day: null, stale: false }), "unknown");
  assert.equal(limitText({ kind: "known", five_hour: { used_percent: "x", resets_at: null }, seven_day: null, stale: false }), "unknown");
  assert.equal(limitFraction({ kind: "unknown" }), null);
  assert.equal(limitFraction({ kind: "unlimited" }), null);
});

test("known limits", () => {
  const l = { kind: "known", five_hour: { used_percent: 42.4, resets_at: 1 }, seven_day: { used_percent: 250, resets_at: null }, stale: true };
  assert.equal(limitText(l), "5h 42% · 7d 100% (old)");
  assert.equal(limitText({ kind: "unlimited" }), "no limit (local)");
  assert.ok(Math.abs(limitFraction(l) - 0.424) < 1e-9);
  // a real 0% is still shown as 0%
  assert.equal(limitText({ kind: "known", five_hour: { used_percent: 0, resets_at: null }, seven_day: null, stale: false }), "5h 0%");
});

test("log is capped to the newest text", () => {
  const out = appendLog("a".repeat(LOG_CAP), "tail");
  assert.equal(out.length, LOG_CAP);
  assert.ok(out.endsWith("tail"));
});

test("failures", () => {
  assert.equal(classifyFailure(401), "wrong-token");
  assert.equal(classifyFailure(403), "refused");
  assert.equal(classifyFailure(0), "offline");
  assert.equal(classifyFailure(500), "server");
});

test("states never produce arbitrary class names", () => {
  assert.equal(stateClass("running"), "s-running");
  assert.equal(stateClass('x" onload="y'), "s-unknown");
  assert.equal(stateLabel("waiting_for_you"), "Needs you");
  assert.equal(stateLabel("???"), "Unknown");
});

test("sorting and age", () => {
  const t = (id, state) => ({ id, state });
  assert.deepEqual(sortTasks([t(1, "done"), t(2, "running"), t(3, "waiting_for_you")]).map((x) => x.id), [3, 2, 1]);
  assert.equal(ageText(100, 130), "just now");
  assert.equal(ageText(0, 7300), "2 h ago");
});
