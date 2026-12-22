---
note: sql-performance
topic: Slow queries and indexes
triggers: ["slow query", "slow queries", "query", "queries", "postgres queries", "sql", "database index", "indexes", "indexing", "n+1", "orm", "query plan"]
roadmap: Part 6, topics 309-313, 317, 341
---
**Decide**
- Which query is slow, measured, and how fast it needs to be. Do not tune by guessing.

**Defaults**
- Look at the plan first: `EXPLAIN ANALYZE` in PostgreSQL (it runs the statement, so wrap writes in a transaction and roll back), `EXPLAIN QUERY PLAN` in SQLite.
- Index the columns used to filter, join and sort. In an index on several columns, those compared with `=` come first, then the range or sort column.
- Select only the columns needed and always limit lists.
- Always pass values as parameters, never by joining strings.

**Pitfalls**
- N+1: one query for a list and one more per row. Log queries for one page load and count them; fix with a join or one `IN` query.
- A function on a column (`lower(email)`) or a pattern starting with `%` cannot use an ordinary index.
- Large `OFFSET` values read and throw away every earlier row; page by the last seen key.
- Every index slows writes and takes space; remove unused ones.
- Building an index on a busy PostgreSQL table blocks writes; `CREATE INDEX CONCURRENTLY` avoids that but cannot run inside a transaction.
- A test table with ten rows proves nothing: the planner may rightly ignore the index.

**Checks**
- The plan and the time before and after, on a realistic amount of data, in the report.
- The results are the same as before the change.
