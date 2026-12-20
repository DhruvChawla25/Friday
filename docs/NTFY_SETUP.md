# Phone notifications with ntfy (Arch laptop + Tailscale)

Friday sends phone notifications through **ntfy**, a small open-source notification server. You run it yourself on the Arch laptop, and only devices on your Tailscale network can reach it: no public server and no account.

Code: `core/src/notify.rs` (task T27). Manual test on your phone: after 19 Dec.

## 1. On the Arch laptop

```sh
# Tailscale (skip if it is already set up)
sudo pacman -S tailscale
sudo systemctl enable --now tailscaled
sudo tailscale up

# ntfy server
sudo pacman -S ntfy        # if it is not in the main repos: yay -S ntfysh-bin
```

Create `/etc/ntfy/server.yml`:

```yaml
base-url: "http://arch-laptop:8090"   # use the laptop's Tailscale name
listen-http: ":8090"
cache-file: "/var/cache/ntfy/cache.db"
cache-duration: "24h"
auth-default-access: "deny-all"       # nobody can read or post without a user
behind-proxy: false
```

Then create a user and allow it on Friday's topic, and start the service:

```sh
sudo ntfy user add dhruv                         # asks for a password
sudo ntfy access dhruv friday rw
sudo systemctl enable --now ntfy
```

**Firewall:** allow port 8090 on the Tailscale interface only, for example with `ufw`:

```sh
sudo ufw allow in on tailscale0 to any port 8090 proto tcp
```

## 2. On your phone
1. Install **Tailscale** and sign in with the same account.
2. Install the **ntfy** app (Android: F-Droid or Play Store; iPhone: App Store).
3. In the app, add the server `http://arch-laptop:8090` with the user from step 1, and subscribe to the topic `friday`.

## 3. On the Mac (Friday Core)
Save the ntfy password in Friday's vault (it is never printed):

```sh
fridayd secret set ntfy-password
```

Friday's settings will point at `http://arch-laptop:8090/friday`, user `dhruv`, password `vault:ntfy-password` (sent as HTTP Basic auth). Sending uses plain HTTP inside the tailnet: Tailscale already encrypts the connection end to end.

## What you will receive

| When | Priority | Example |
|---|---|---|
| A task needs your approval | 5 (urgent) | "Task 7 wants to deploy with vercel. Reply: fridayd approve 7 or fridayd reject 7" |
| A task failed | 4 | "Task 9 failed: every AI hit its limit" |
| A task finished | 3 | "Task 3 done: site ready" |
| Daily summary | 2 | "3 done, 1 waiting, Claude 34% used" |

In **study mode** (T28) only approvals and failures notify; the rest waits for the daily summary.

Messages are redacted before sending: vault values and anything that looks like a key are replaced with `[secret]`.
