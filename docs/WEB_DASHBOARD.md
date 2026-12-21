# Web dashboard (iPad and Windows)

Friday Core serves a small dashboard at its own address. It shows the task queue with a live log, approvals (Approve / Reject), your AI agents with their limits (a number Friday cannot know reads "unknown", never 0%), and a box to add a task.

## Open it from an iPad

1. On the Friday server run `fridayd serve --tailnet` (see [SERVER_SETUP.md](SERVER_SETUP.md)).
2. Install Tailscale on the iPad, sign in to the same tailnet, and switch it on.
3. In Safari open `http://<server Tailscale address>:7341/` (the `100.x.y.z` address, or the machine name Tailscale shows). Use the Tailscale address: Core refuses any other `Host` name.
4. Paste the token once. It is the content of the `api-token` file next to Friday's database (on the server: `~/.local/share/friday/api-token`; on a Mac: `~/Library/Application Support/Friday/api-token`). Copy it to the iPad with AirDrop or a password manager, not by chat.
5. Optional: Share, then Add to Home Screen.

On Windows it is the same URL in any browser. Keys: `/` jumps to the new-task box, Enter adds the task, Shift+Enter adds a line, Tab and Enter work on every button.

"Forget token" removes it from the browser. To change the token, delete the `api-token` file and restart `fridayd serve`.

## Safety

- The page files hold no data and no token. Every data call sends `Authorization: Bearer <token>`; without it Core answers 401.
- The token is kept in this browser's `localStorage` (same origin only), so you type it once. It is never put in a URL. A strict Content-Security-Policy (self only, no inline script) plus rendering all server text with `textContent` is what keeps stolen-script attacks out of that storage. Use a private device. "Forget token" clears it.
- No CORS headers are sent. The `Host` check applies to the page files too.
- It is plain HTTP, which is fine only because Tailscale encrypts the link. Do not expose the port any other way.

## Changing it

The source is `web/src/*.ts`. Run `cd web && npm install && npm run build` and commit the output in `core/web/` (Core embeds it, so `cargo build` needs no Node). `npm test` runs the logic tests.
