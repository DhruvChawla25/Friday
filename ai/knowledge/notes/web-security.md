---
note: web-security
topic: Common web vulnerabilities
triggers: ["security", "secure", "vulnerability", "vulnerabilities", "xss", "csrf", "sql injection", "owasp", "cors", "file upload", "security header", "api key"]
roadmap: Part 6, topics 330-331; Part 8, topic 395; Part 15, topics 628-629; Part 16, topics 650-651, 657, 659, 667-671, 677-678, 681-684, 688-691, 707
---
**Decide**
- What is worth protecting, who could reach it, and which inputs come from outside: forms, URLs, headers, files, webhooks, other sites.
- Test only systems the user owns or has written permission for.

**Defaults**
- Queries with parameters; programs started with an argument list, never a shell string.
- Let the template engine escape output. If HTML from users is needed, clean it with a maintained sanitiser.
- Cookie sessions: `SameSite` plus a CSRF token or an origin check on every change.
- Headers: a Content-Security-Policy, HSTS once HTTPS works everywhere, `X-Content-Type-Options: nosniff`, and `frame-ancestors` against framing.
- Keys only in server environment variables; `.env` ignored by git, `.env.example` with names and no values.

**Pitfalls**
- CORS is not access control. Never reflect any origin while allowing credentials.
- Uploads: limit the size, check the real type, choose the file name yourself, store outside the web root.
- Fetching an address given by a user can reach internal services: allow known hosts, block private ranges, recheck redirects.
- Copying a whole request body into a record lets a user set `is_admin`; list the allowed fields.
- A key that was ever committed is leaked: replace it. Deleting the file is not enough.

**Checks**
- The package manager's audit, with real findings separated from noise.
- Try another user's id, a script tag in every text field, and `../` in every file name.
- Debug mode, stack traces and `.git` are not reachable in production.
