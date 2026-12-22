---
note: linux-server
topic: Running a small Linux server
triggers: ["linux", "server", "systemd", "ssh", "vps", "firewall", "arch laptop", "home server"]
roadmap: Part 0, topics 13-21; Part 8, topics 381-386, 389, 411
---
**Decide**
- Who needs to reach it. Default: only the user's own devices over Tailscale, with no port open to the internet.
- What runs directly on the machine and what runs in containers.

**Defaults**
- SSH with keys. Before turning off password or root login, confirm that a second session with the key works.
- Each long-running program is a systemd service with `Restart=on-failure`, its own user or a user service, and an explicit working directory.
- Apps listen on `127.0.0.1`; only the reverse proxy listens on the Tailscale address.
- Settings in a file only the service can read (mode 600), loaded with `EnvironmentFile=`.
- Write each change into a script or the README so the machine can be rebuilt.

**Pitfalls**
- systemd does not read `.zshrc` or `.bashrc`: use full paths and set variables in the unit.
- After editing a unit: `systemctl daemon-reload`, then restart. `enable` alone does not start it now.
- User services stop at logout unless lingering is on (`loginctl enable-linger`).
- Being in the `docker` group is equal to having root.
- A firewall mistake can lock you out: allow SSH first and keep a session open.
- On Arch, do full upgrades (`pacman -Syu`); installing against a refreshed list without upgrading can break packages.
- Full disks look like random failures: check `df -h` and log size early.

**Checks**
- `systemctl status`, then `journalctl -u <name>`, with no repeating restarts.
- `ss -tlnp` shows only the expected addresses and ports.
- With the user's agreement, reboot once and confirm that everything comes back.
