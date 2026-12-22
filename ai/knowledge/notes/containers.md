---
note: containers
topic: Docker images and Compose
triggers: ["docker", "dockerfile", "docker compose", "compose file", "container", "docker image"]
roadmap: Part 8, topics 390-395
---
**Decide**
- Does it need a container? A static site or a single binary may not. Friday's own server deploys expect a compose file in the project.
- What must survive a rebuild (database, uploads). That goes in a named volume; everything else can be thrown away.

**Defaults**
- Build in stages: a full image to build, a small one to run, holding only what is needed at run time.
- Copy the lock file and install dependencies before copying the source, so the cache works.
- Run as a user other than root. Pin the base image to a specific version, not `latest`.
- `.dockerignore` with `.git`, `node_modules`, build output and `.env*`.
- Settings through environment variables at start, never baked into the image.
- In Compose: `restart: unless-stopped`, a health check, and ports on localhost only, such as `"127.0.0.1:8080:3000"`.

**Pitfalls**
- Docker writes its own firewall rules: a port published as `"8080:3000"` listens on every address, even when `ufw` blocks it.
- Inside a container `localhost` is the container itself. Other services are reached by their Compose service name, and the app must listen on `0.0.0.0`.
- Build arguments and deleted files stay visible in image layers. Never pass keys that way.
- `depends_on` alone waits for start, not for ready.
- `docker compose down -v` deletes the volumes and the data in them.
- An image built on an Apple silicon Mac is ARM; a PC server needs `linux/amd64`, or build it there.

**Checks**
- Build without cache, start, call the health address, restart, and confirm the data is still there.
