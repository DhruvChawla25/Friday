# Friday server on the Arch laptop

The Arch laptop becomes Friday's server: it does the heavy computing (long agent tasks, the local model) and hosts your apps. Your Mac, phone or any browser reaches it **over Tailscale only**, never the public internet.

Plan: TASKS.md, "Arch server" (T59–T66). Script: [`server/setup-arch.sh`](../server/setup-arch.sh).

```
Mac / phone / browser ──Tailscale──▶ Arch laptop
                                       ├── fridayd serve --tailnet  (tasks, approvals, API)
                                       ├── Ollama                   (Friday's brain)
                                       ├── Docker + Caddy           (your apps)
                                       └── ntfy                     (phone notifications, NTFY_SETUP.md)
```

## Run the setup (on the laptop)

```sh
git clone https://github.com/DhruvChawla25/Friday.git ~/Friday
~/Friday/server/setup-arch.sh
```

It asks before every step, and is safe to run again: steps that are already done are skipped.

| Step | What it does | Why |
|---|---|---|
| 1 | Installs `tailscale docker docker-compose caddy ollama` with pacman | Everything the server needs |
| 2 | Starts `tailscaled`, `docker`, `ollama`; optionally adds you to the `docker` group | Run apps without sudo. Note: the docker group is root-equivalent |
| 3 | `tailscale up` | Joins your tailnet, so your Mac and phone can reach it |
| 4 | Builds `fridayd` from `core/` and installs it to `~/.local/bin` | Needs Rust (`sudo pacman -S rustup && rustup default stable`) |
| 5 | Creates the systemd **user** service `fridayd.service` running `fridayd serve --tailnet`, and optionally `loginctl enable-linger` | Runs in the background, even when you are logged out |
| 6 | `ollama pull qwen2.5:7b-instruct` (about 4.7 GB) | Friday's brain; set `FRIDAY_MODEL` for another model |

## Safety
- `fridayd serve --tailnet` listens on `127.0.0.1` and on the laptop's **Tailscale address only** (100.64.0.0/10). It refuses any other address, so nothing is reachable from your Wi-Fi or the internet.
- Every request needs the API token in `~/.local/share/friday/api-token` (readable only by you). Copy it to your Mac once, over Tailscale, and never paste it into chat.
- Deploying, deleting and restarting still go through Friday's approval gates.

## Link your Mac (once)

```sh
fridayd server connect http://<laptop tailscale address>:7341
```

It asks for the token from `~/.local/share/friday/api-token` on the laptop (typing is hidden), checks the server answers, then saves the address in `server.txt` and the token in your Keychain as `vault:friday-server`. Nothing is saved if the check fails.

## Useful commands (on the laptop)

```sh
systemctl --user status fridayd        # is it running?
journalctl --user -u fridayd -f        # live logs
tailscale ip -4                        # the laptop's Tailscale address
ollama list                            # downloaded models
```

## Your apps (T62–T64)
`apps.txt` (next to the task database) lists them: `name | http://address:port | start command | stop command`. An optional fifth field, like `127.0.0.1:3001`, says where the app really listens if that is not the port in its address.

```sh
fridayd app start|stop|restart <name>   # runs the command from apps.txt (timeout, audit log), then checks the address
fridayd app status [name]               # is it up? (HTTP check)
fridayd server status                   # online, load, memory, disk, Ollama models, apps up (--local for this machine)
fridayd server caddy --write ~/Caddyfile   # one Tailscale-only site per app; then: caddy reload --config ~/Caddyfile
```
`fridayd server status` asks the server's Friday API: the address comes from `server.txt`, the token from the vault (`fridayd secret set friday-server`). `fridayd app` also takes plain words: `fridayd app "open my tracker"`. App commands run on the machine where `fridayd` runs, so run `fridayd app ...` on the server. Apps must listen on `127.0.0.1:<port>` only (compose: `"127.0.0.1:8081:80"`); Caddy serves the same port on the Tailscale address.

## Deploying a project (T65)
```sh
fridayd server deploy ~/Projects/coffee --port 8080 [--name coffee-site]   # asks first: files a deploy approval
fridayd approve <task>                                                     # you say yes
fridayd server deploy ~/Projects/coffee --port 8080 --task <task>          # copies over SSH, docker compose up -d, adds it to apps.txt, checks it answers
```
The folder needs a compose file. `.env` files, keys, `.git`, `node_modules`, credentials and symlinks are never copied: create any `.env` on the server yourself. A file with something that looks like a key or token inside stops the deploy. The app lands in `~/apps/<name>` on the server. The `apps.txt` line starts and stops it over SSH, so `fridayd app start <name>` works from the Mac too. Needs `ssh` and `rsync` on the Mac, and `FRIDAY_SERVER_SSH=user@host` if your SSH user differs.

## Next
- T60–T65 add the server API on Tailscale, sending tasks from the Mac, running your apps, status, Caddy and deploys.
- T66 is the real setup on the laptop, when you are at it.
