# Knowledge notes

Short engineering checklists that make Friday's briefs better. When a request mentions a note's topic, Prompt Forge adds the note to the end of the brief it writes for the agent. Source of topics: the 831-topic [complete engineer roadmap](complete-engineer-roadmap.md).

A playbook says **how to do a kind of task** (build a website, fix a bug). A note says **what an engineer would watch for in one area** (sign-in, migrations, containers). A brief has one playbook and at most two notes.

## See what matches

```sh
fridayd knowledge "add a login page to my app"   # the notes this request gets, and why
fridayd knowledge                                # every note
fridayd forge "add a login page to my app"       # the whole brief, notes included
```

## Format

One file per note in `notes/`, named after its id:

```
---
note: api-design
topic: Designing an HTTP API
triggers: ["api", "endpoint", "webhook"]
roadmap: Part 6, topics 297-307
---
**Decide**     what to settle before writing code
**Defaults**   what to do when nobody said otherwise
**Pitfalls**   mistakes that are easy to make and costly to find
**Checks**     how to prove the work is right
```

- **At most 250 words**, about 1,600 characters. Small local models read these briefs too. A longer note is refused.
- **Triggers** are whole words or phrases in lowercase; a plural "s" matches by itself. Longer triggers count more. Each one belongs to a single note. A word that marks a request as private ("password", "secret", "bank") can never match, so do not use it.
- Write only what changes a decision. Leave out definitions, version numbers and anything you are not sure of.
- Notes must agree with Friday's rules: nothing is deployed, bought, deleted or pushed to `main` without the user's yes.

`cargo test knowledge` checks every note against these rules.

## When notes are left out
- The request is private (the same check that keeps a task on local models).
- It is tiny: one or two words, a short factual question ("what is a JWT?"), or a short command ("open GitHub").
- Nothing matches. The whole section is also capped at 3,800 characters.

## What is covered

| Note | Topic | Roadmap |
|---|---|---|
| `api-design` | Designing an HTTP API | Part 6, topics 297-307, 329, 336, 339, 341-342 |
| `auth` | Sign-in, sessions and permissions | Part 6, topics 322-328; Part 16, topics 651-654, 694-695, 698-703 |
| `backups-monitoring` | Backups, monitoring and logs | Part 6, topic 342; Part 8, topics 403, 409-411; Part 17, topics 780-781 |
| `ci` | Continuous integration and releases | Part 3, topics 197, 199; Part 8, topic 396; Part 14, topics 618-619 |
| `containers` | Docker images and Compose | Part 8, topics 390-395 |
| `database-design` | Schemas and migrations | Part 2, topic 164; Part 6, topics 308-317 |
| `debugging` | Finding the real cause of a bug | Part 0, topics 29-30; Part 1, topics 82-85, 101; Part 2, topic 154 |
| `deployment` | Going live, HTTPS and rollback | Part 4, topic 264; Part 8, topics 376-380, 387-388, 395, 413-415, 418 |
| `frontend-react` | React and Next.js front ends | Part 4, topics 246-262; Part 5, topics 265-288, 290-291 |
| `git-workflow` | Branches, commits and pull requests | Part 3, topics 173-192, 198-202; Part 18, topics 790, 800 |
| `linux-server` | Running a small Linux server | Part 0, topics 13-21; Part 8, topics 381-386, 389, 411 |
| `sql-performance` | Slow queries and indexes | Part 6, topics 309-313, 317, 341 |
| `testing` | Writing tests that catch bugs | Part 1, topic 108; Part 5, topics 294-295; Part 6, topic 343; Part 18, topic 801 |
| `ui-accessibility` | Responsive, accessible pages | Part 4, topics 211-212, 218-229, 245; Part 5, topics 278, 292; Part 18, topic 804 |
| `web-performance` | Making pages and apps faster | Part 5, topics 288, 293; Part 6, topic 340; Part 8, topic 401; Part 18, topic 802 |
| `web-security` | Common web vulnerabilities | Part 6, topics 330-331; Part 8, topic 395; Part 15, topics 628-629; Part 16, topics 650-651, 657, 659, 667-671, 677-678, 681-684, 688-691, 707 |

| Roadmap part | State |
|---|---|
| 0 Using a computer | Server and error-reading topics covered; the rest is for people learning, no note planned |
| 1 Python | Only testing and debugging; language notes left |
| 2 Computer science | Only databases and race conditions; the rest left |
| 3 Git and GitHub | Covered |
| 4 Web fundamentals | Layout, accessibility, forms, TypeScript and hosting covered; SEO left |
| 5 React and Next.js | Mostly covered; SEO and PWA left |
| 6 Backend, databases, auth | Mostly covered; left: NoSQL, Redis, vector databases, email, background jobs, WebSockets, GraphQL, gRPC, payments |
| 7 AI inside a website | Left (next in line) |
| 8 Deployment | Small-server topics covered; left: large clouds, serverless, load balancers, Kubernetes, Terraform, GPU hosting, legal pages |
| 9–13 Maths, machine learning, own LLM | Left |
| 14 Open-source projects | Only CI and releases; publishing packages, CLIs, extensions and MCP servers left |
| 15 Security foundations | Only threat modelling; the rest left |
| 16 Attack types | The common ones, from the builder's side; rarer ones left |
| 17 Security scanner SaaS | Only monitoring and backups; the rest left |
| 18 Professional skills | Testing, performance, review, commits and accessibility; system design left |
| 19–20 Own projects, career | Not useful in a brief, no note planned |
