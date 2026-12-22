---
note: debugging
topic: Finding the real cause of a bug
triggers: ["bug", "crash", "crashes", "error", "exception", "broken", "not working", "failing", "debug", "stack trace", "memory leak", "regression"]
roadmap: Part 0, topics 29-30; Part 1, topics 82-85, 101; Part 2, topic 154
---
**Decide**
- What exactly happens, what should happen, since when, and for whom. Is it every time or sometimes?

**Defaults**
- Reproduce it first and shrink it to the smallest case that still fails.
- Read the whole error and the first line of the stack trace that is in the project's own code. In a long log, the first error matters most.
- Ask what changed: recent commits, dependencies, settings, data. `git bisect` finds the commit when an older version worked.
- One guess at a time: say what you expect to see, check it, keep or drop it.
- Follow the value from where it is wrong back to where it was last right.
- Fix the cause, add a test that failed before, then look for the same mistake elsewhere.

**Pitfalls**
- Changing several things at once, so nobody knows which one helped.
- Catching and hiding the error, adding a sleep, or adding a null check without knowing why the value is missing.
- Running old code: check the build, the cache, the branch and which copy is running.
- "Sometimes" usually means order or timing, shared state, time zone, or data that differs.
- Memory that keeps growing: compare two heap snapshots; look for listeners, timers and caches that are never cleared.

**Checks**
- The original steps now work, the new test fails without the fix, and the full suite passes.
- Debug output is removed.
- The report names the root cause in one or two sentences, or says it was not found and what was ruled out.
