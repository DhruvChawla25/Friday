---
note: database-design
topic: Schemas and migrations
triggers: ["database", "schema", "migration", "postgres", "postgresql", "sqlite", "mysql", "prisma", "data model", "foreign key"]
roadmap: Part 2, topic 164; Part 6, topics 308-317
---
**Decide**
- SQLite for one app on one machine; PostgreSQL when several services or many writers share the data. Use something else only for a stated reason.
- What must never be false (one email per user, no order without a customer). Put those rules in the database, not only in code.

**Defaults**
- Every table: a primary key, `NOT NULL` unless empty has a meaning, foreign keys, and unique constraints for natural keys.
- Times stored in UTC (`timestamptz` in PostgreSQL). Money as integer minor units or exact decimals, never floats.
- Schema changes only through migration files kept in git, using the tool the project already has.
- Several writes that belong together go in one transaction; no network calls inside it.

**Pitfalls**
- SQLite does not enforce foreign keys unless `PRAGMA foreign_keys = ON` is set on each connection.
- PostgreSQL does not index foreign key columns by itself.
- Renaming or dropping a column while old code still runs breaks it: add the new one, copy, switch the code, remove the old one later.
- Read, then write, loses updates when two requests overlap: use one atomic statement, a constraint or a lock.
- Editing a migration that has already run somewhere; write a new one.

**Checks**
- Migrations run on an empty database and on a copy with realistic data.
- Take a backup before any migration that drops or rewrites data, and ask the user first.
