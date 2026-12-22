---
note: testing
topic: Writing tests that catch bugs
triggers: ["test", "unit test", "integration test", "end-to-end", "e2e", "playwright", "coverage", "tdd", "flaky"]
roadmap: Part 1, topic 108; Part 5, topics 294-295; Part 6, topic 343; Part 18, topic 801
---
**Decide**
- What would hurt most if it broke: money, data loss, sign-in, the main task. Test that first.
- The cheapest level that would catch it: a unit test for logic, an integration test for database and API code, a few end-to-end tests for the main paths.

**Defaults**
- Use the test runner the project already has and copy the style of nearby tests.
- One behaviour per test, named after it. Prepare, act, check.
- Test through the public interface, so refactoring does not break the test.
- Bug fixes start with a test that fails for the right reason.
- Fake only what is slow, costs money or leaves the machine. Use a real throwaway database for database code.
- Pass in the clock, random values and network so tests can control them.

**Pitfalls**
- A test that cannot fail: break the code once and watch it go red.
- Fixed sleeps make flaky tests; wait for the condition instead.
- Tests that share state or depend on order.
- Large snapshots that everyone accepts without reading.
- Weakening or skipping a failing test to get a green run. Say so in the report instead.
- Coverage shows what was never run, not that the rest is right.

**Checks**
- Edges covered: empty, one, many, too long, wrong type, no permission, the other service being down.
- The whole suite passes twice in a row, with the command and its output in the report.
