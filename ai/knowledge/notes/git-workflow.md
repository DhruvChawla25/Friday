---
note: git-workflow
topic: Branches, commits and pull requests
triggers: ["git", "commit", "branch", "merge conflict", "rebase", "pull request", "github", "gitignore"]
roadmap: Part 3, topics 173-192, 198-202; Part 18, topics 790, 800
---
**Decide**
- One branch and one pull request per piece of work. Split it if the title needs "and".

**Defaults**
- Run `git status` and `git diff` before starting and before each commit. Changes that were already there belong to the user: leave them alone.
- Branch from the up-to-date main branch, with a short descriptive name.
- Small commits that each build. The subject says what changes; the body says why. Follow the style in `git log`.
- Add files by name, not everything at once.
- The pull request says what changed, why, how it was tested, and what the reviewer should look at.
- To undo something already shared, use `git revert`.

**Pitfalls**
- Never push to `main`, force-push, or rewrite shared history without the user asking for exactly that.
- `git reset --hard`, `git clean` and `git checkout -- <file>` destroy uncommitted work for good. Commit or copy it first.
- A file that is already tracked stays tracked after it is added to `.gitignore`; use `git rm --cached`.
- Resolving a conflict by taking one side whole can drop the other person's fix: read both, then run the tests.
- Build output, dependencies, large binaries and `.env` files do not belong in the repository.
- `git reflog` can often recover a lost commit; try it before redoing work.

**Checks**
- The diff against main holds only this task's changes, with no debug output and no keys.
- Tests pass on the branch after bringing in the latest main.
