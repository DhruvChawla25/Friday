---
note: ci
topic: Continuous integration and releases
triggers: ["ci", "ci/cd", "github actions", "workflow file", "build pipeline", "linter", "release", "changelog", "dependabot"]
roadmap: Part 3, topics 197, 199; Part 8, topic 396; Part 14, topics 618-619
---
**Decide**
- What must pass before merging: format, lint, type check, tests, build. Leave slow extras to a nightly run.
- Whether CI may deploy at all. By default it only builds and tests; deploying waits for the user.

**Defaults**
- CI runs the same commands a developer runs, kept in one place (`make check`, package scripts).
- Run on pull requests and on the main branch. Fast checks first; cancel older runs of the same branch.
- Install exactly from the lock file (`npm ci`, `cargo --locked`) and pin the language version.
- Cache downloads, keyed by the lock file.
- Workflow token read-only; give one job more only when it needs it. Set a time limit on each job.
- Releases come from a version tag, with notes written for users.

**Pitfalls**
- Putting a pull request title or branch name straight into a `run:` script lets outsiders run commands: pass it through an environment variable and quote it.
- `pull_request_target` runs with secrets; never check out and run a stranger's code there.
- Third-party actions can change under a tag: pin them to a full commit hash.
- Retrying until green hides a real race.
- "Works here, fails in CI": look for case-sensitive file names, time zone, missing environment variables and files never committed.

**Checks**
- Break a test on purpose once and confirm that CI blocks the merge.
- Logs show no secrets, and a new clone passes with the documented commands.
