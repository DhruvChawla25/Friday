---
note: auth
topic: Sign-in, sessions and permissions
triggers: ["login", "log in", "sign in", "sign up", "signup", "authentication", "authorization", "oauth", "jwt", "session", "user role", "permission"]
roadmap: Part 6, topics 322-328; Part 16, topics 651-654, 694-695, 698-703
---
**Decide**
- Does it need accounts at all? If yes, prefer the framework's maintained library or a provider over writing your own.
- Who may see and change each kind of record. Write it as a short table before coding.

**Defaults**
- Browser apps: a random session id in a cookie with `HttpOnly`, `Secure` and `SameSite=Lax`, the session stored on the server so it can be ended.
- Passwords hashed with Argon2id or bcrypt through a known library; never encrypted, never a plain fast hash.
- Issue a new session id at sign-in; end sessions at sign-out and after a password change.
- Limit attempts on sign-in, sign-up and reset.
- OAuth: authorization code flow with PKCE, check `state`, exact redirect addresses.

**Pitfalls**
- Checking only that someone is signed in. Every read and write must also check that this user may touch this record, on the server.
- Hiding a button is not a permission check.
- Different messages for "no such user" and "wrong password" reveal who has an account.
- Reset links: random, single use, short-lived, and stored hashed.
- JWTs cannot easily be revoked: keep them short-lived, fix the accepted algorithm, check expiry and audience. Keep tokens out of `localStorage`.

**Checks**
- Tests: signed out, wrong user, normal user on an admin route, expired session, changed id in the URL.
- No password, token or reset link appears in logs.
