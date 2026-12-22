---
note: api-design
topic: Designing an HTTP API
triggers: ["api", "rest api", "endpoint", "backend", "webhook", "pagination", "openapi", "status code"]
roadmap: Part 6, topics 297-307, 329, 336, 339, 341-342
---
**Decide**
- Who calls it: only this app's own pages, or other clients too? Only the second needs versioning and published docs.
- What each call may do and for whom, before writing handlers.

**Defaults**
- JSON over REST: nouns in paths, GET never changes data, PUT and DELETE safe to repeat.
- Validate every input at the edge with a schema (Zod, Pydantic or the framework's own) and reject unknown or oversized input.
- Status codes: 400 or 422 bad input, 401 not signed in, 403 not allowed, 404 not found, 409 conflict, 429 too many requests, 5xx our fault.
- One error shape everywhere: a stable code, a readable message, a request id.
- Every list is paginated with a maximum page size; use a cursor when the data grows or changes often.
- Timeouts on every outgoing call. Retry only calls that are safe to repeat, with growing delays.

**Pitfalls**
- Returning whole database rows leaks fields; choose the output fields explicitly.
- Webhooks arrive twice and out of order: verify the signature on the raw body, store the event id, answer fast, do the work afterwards.
- A create call that is retried makes duplicates; accept an idempotency key where that matters.
- Stack traces and SQL errors must not reach the client.

**Checks**
- Tests for one good call, bad input, not signed in, someone else's record, and not found.
- A curl example for each endpoint in the README, run for real.
