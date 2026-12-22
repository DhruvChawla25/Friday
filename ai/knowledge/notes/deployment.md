---
note: deployment
topic: Going live, HTTPS and rollback
triggers: ["deploy", "deployment", "go live", "caddy", "nginx", "reverse proxy", "https", "certificate", "domain", "dns", "rollback", "hosting", "vercel"]
roadmap: Part 4, topic 264; Part 8, topics 376-380, 387-388, 395, 413-415, 418
---
**Decide**
- Who should see it. Default: a preview on the user's own server over Tailscale. Public hosting, a domain or anything paid needs the user's yes first.
- How to go back to the previous version, before deploying the new one.

**Defaults**
- Static site: any static host. App with a server: container or systemd service behind a reverse proxy.
- Build once and deploy that result; only environment variables differ between places.
- Caddy gets and renews HTTPS certificates by itself when the domain points at the server and it is reachable; nginx needs a tool such as Certbot.
- A `/health` address that checks the app can do its work.
- Keep the previous version ready: image tag, release folder or the host's own rollback.
- Database changes must work with both the old and the new code.

**Pitfalls**
- Variables read at build time are fixed in the build; changing them on the host needs a new build.
- Old DNS answers stay until their TTL runs out: lower it before a move, and keep the old host a while.
- Behind a proxy, the app needs the forwarded host, protocol and client address, trusted only from that proxy. WebSockets need upgrade support.
- Single-page apps need unknown paths sent to `index.html`; an API must still answer 404.
- Missing production variables: stop at start-up with a clear message.

**Checks**
- Open the real address from another device: main pages, a deep link, a form, no HTTPS warnings.
- The report gives the address, the update command and the rollback command.
