---
note: backups-monitoring
topic: Backups, monitoring and logs
triggers: ["backup", "back up", "restore", "monitoring", "uptime", "logging", "health check", "alerting", "disk space"]
roadmap: Part 6, topic 342; Part 8, topics 403, 409-411; Part 17, topics 780-781
---
**Decide**
- How much data may be lost (an hour, a day) and how long a repair may take. That sets the schedule.
- What cannot be recreated: database, uploads, settings and keys. Code is already in git.

**Defaults**
- Automatic daily backup, with at least one copy on another machine, encrypted if it leaves the user's devices.
- Use the database's own tool: `pg_dump` for PostgreSQL, `.backup` or `VACUUM INTO` for SQLite.
- Keep several days and a few older copies, and delete the rest by rule.
- One outside check that the site answers, plus alerts for a failed backup, a nearly full disk and a service that keeps restarting.
- Logs: one line per event with time, level, request id and what failed. Rotate them.

**Pitfalls**
- Copying a live database file can give a broken copy, and in SQLite it may miss the `-wal` file.
- A copy on the same disk, or a mirror that also copies deletions, is not a backup.
- A backup job that fails silently: alert when no new file appears, not only on errors.
- Monitoring that runs on the machine it watches goes down with it.
- Alerts nobody acts on hide the real one.
- Passwords, tokens, cookies and message contents do not belong in logs.

**Checks**
- Restore the newest backup into an empty place, open the app on it and count some rows. Until that has worked once, there is no backup.
- Stop the service on purpose, with the user's agreement, and confirm that the alert arrives.
