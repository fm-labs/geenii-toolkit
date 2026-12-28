# Deploying with Docker Compose

This guide runs the geenii-toolkit web build (the launcher plus the `text-analyze`, `text-normalize`, `image-convert` and `image-resize` microapps) from the prebuilt image **`fmlabs/geenii-toolkit`** on Docker Hub. You don't need a Rust, Node or pnpm toolchain on the server.

The container only serves static files. All text and image processing happens in the visitor's browser, so files are never uploaded to the server, and the server has no volumes, database or secrets.

## What the image provides

| Property | Value |
|---|---|
| Image | `fmlabs/geenii-toolkit:<tag>` |
| Server | nginx (unprivileged Alpine image) |
| Container port | `8080` (HTTP) |
| User | `101` (`nginx`), not root |
| Health endpoint | `GET /healthz` → `200 ok` (also used by the image's built-in `HEALTHCHECK`) |
| Web root | `/usr/share/nginx/html` (contents of `dist/web`) |
| nginx site config | `/etc/nginx/conf.d/default.conf` (source: `docker/nginx.conf`) |
| Writable paths needed | `/tmp` only |

Each response includes a strict Content-Security-Policy (`script-src 'self' 'wasm-unsafe-eval'`) and the `nosniff`, `no-referrer`, COOP and Permissions-Policy headers. `.wasm` files are served as `application/wasm`. JS, CSS, JSON and WASM are gzip-compressed.

## Prerequisites

- Docker Engine with the Compose v2 plugin (`docker compose version`).
- Network access to Docker Hub. If the repository is private, run `docker login` on the host first, with an account or access token that can pull `fmlabs/geenii-toolkit`.
- The image architecture must match the host (`linux/amd64` or `linux/arm64`). See [Publishing the image](#publishing-the-image).

## Quick start

Create a directory on the server, such as `/opt/geenii-toolkit`, with this `compose.yaml`:

```yaml
services:
  toolkit:
    image: fmlabs/geenii-toolkit:${TOOLKIT_TAG:-latest}
    restart: unless-stopped
    ports:
      - "8080:8080"
```

Start it:

```sh
docker compose up -d
docker compose ps        # STATUS shows "healthy" after a few seconds
```

Open **http://SERVER:8080/**.

## Recommended production setup

This file pins the image version, publishes the port on loopback only (put a TLS proxy in front, see below), and hardens the container. The image only reads files, so it runs with a read-only root filesystem.

`compose.yaml`:

```yaml
services:
  toolkit:
    image: fmlabs/geenii-toolkit:${TOOLKIT_TAG:?set TOOLKIT_TAG in .env}
    restart: unless-stopped
    ports:
      - "${TOOLKIT_BIND:-127.0.0.1}:${TOOLKIT_PORT:-8080}:8080"
    read_only: true
    tmpfs:
      - /tmp                       # nginx pid file and temp buffers
    cap_drop:
      - ALL
    security_opt:
      - no-new-privileges:true
    deploy:
      resources:
        limits:
          cpus: "0.50"
          memory: 128M
    logging:
      driver: json-file
      options:
        max-size: "10m"
        max-file: "3"
```

`.env` (same directory):

```dotenv
TOOLKIT_TAG=0.1.0         # the tag you published; never "latest" in production
TOOLKIT_BIND=127.0.0.1    # 0.0.0.0 to expose directly without a proxy
TOOLKIT_PORT=8080
```

For fully reproducible deployments, pin the image digest instead of a tag: `image: fmlabs/geenii-toolkit@sha256:<digest>`. To find the digest, run `docker buildx imagetools inspect fmlabs/geenii-toolkit:0.1.0`.

## HTTPS with a reverse proxy (Caddy)

The image serves plain HTTP. This example adds Caddy, which gets and renews a Let's Encrypt certificate automatically. Only Caddy publishes ports; the toolkit container is reachable only on the internal Compose network.

`compose.yaml`:

```yaml
services:
  toolkit:
    image: fmlabs/geenii-toolkit:${TOOLKIT_TAG:?set TOOLKIT_TAG in .env}
    restart: unless-stopped
    expose:
      - "8080"
    read_only: true
    tmpfs:
      - /tmp
    cap_drop:
      - ALL
    security_opt:
      - no-new-privileges:true
    logging:
      driver: json-file
      options:
        max-size: "10m"
        max-file: "3"

  caddy:
    image: caddy:2-alpine
    restart: unless-stopped
    ports:
      - "80:80"
      - "443:443"
      - "443:443/udp"              # HTTP/3
    environment:
      TOOLKIT_DOMAIN: ${TOOLKIT_DOMAIN:?set TOOLKIT_DOMAIN in .env}
    volumes:
      - ./Caddyfile:/etc/caddy/Caddyfile:ro
      - caddy_data:/data           # certificates; keep this volume
      - caddy_config:/config
    depends_on:
      toolkit:
        condition: service_healthy

volumes:
  caddy_data:
  caddy_config:
```

`Caddyfile`:

```caddyfile
{$TOOLKIT_DOMAIN} {
	reverse_proxy toolkit:8080
	header Strict-Transport-Security "max-age=31536000"
}
```

`.env`:

```dotenv
TOOLKIT_TAG=0.1.0
TOOLKIT_DOMAIN=toolkit.example.com
```

The DNS record for `TOOLKIT_DOMAIN` must point to the host, and ports 80 and 443 must be reachable from the internet so the certificate can be issued.

If you use another proxy (Traefik, an existing nginx, a cloud load balancer), forward to the container's port 8080 and keep these properties:

- Pass the upstream response headers through unchanged, especially `Content-Security-Policy` and `Content-Type: application/wasm`.
- Don't inject scripts or rewrite HTML. Under the CSP, injected inline scripts are blocked.
- Use `GET /healthz` for the proxy's health checks.
- Directory redirects (`/text-analyze` → `/text-analyze/`) use a host-relative `Location`, so the app works under any host name or port without proxy rewrites. Serve it at the root of a (sub)domain. Under a path prefix such as `/tools/`, the proxy must also rewrite those redirect `Location` headers.

## Operating the deployment

All commands run in the directory that contains `compose.yaml`.

| Task | Command |
|---|---|
| Start / apply changes | `docker compose up -d` |
| Status and health | `docker compose ps` |
| Follow logs | `docker compose logs -f toolkit` |
| Update to a new version | set `TOOLKIT_TAG` in `.env`, then `docker compose pull && docker compose up -d` |
| Roll back | set the previous `TOOLKIT_TAG`, then `docker compose up -d` |
| Stop and remove | `docker compose down` (add `-v` only if you want to delete Caddy's certificates too) |
| Remove old images | `docker image prune` |

An update replaces the container in about a second. Open pages keep working because the microapps are static, but a module download that is in progress during the restart fails and must be retried.

## Verifying a deployment

```sh
BASE=http://127.0.0.1:8080        # or https://toolkit.example.com

curl -fsS  $BASE/healthz                                   # ok
curl -fsSI $BASE/text-analyze/ | grep -i content-security  # CSP present
curl -fsSI $BASE/modules/image/0.1.0/image.core.wasm | grep -i content-type   # application/wasm
curl -fsS  $BASE/modules/manifest.json                     # module versions + SHA-256
```

Then open the launcher in a browser, run each microapp once with **Load sample** / **Use sample**, and check that the browser console shows no CSP errors.

## Customizing the nginx configuration

To change the caching policy, headers or anything else, mount your own site config over the built-in one. Copy `docker/nginx.conf` from the repository as a starting point:

```yaml
services:
  toolkit:
    # ...
    volumes:
      - ./nginx.conf:/etc/nginx/conf.d/default.conf:ro
```

The configuration includes `/etc/nginx/snippets/security-headers.conf`. Mount a replacement there too if you change the headers. A common change is to serve `/modules/` with `Cache-Control: public, max-age=31536000, immutable` once every release has its own version. See the cache section of [DEPLOYMENT.md](DEPLOYMENT.md).

## Publishing the image

Maintainers build and push the image from the repository root. A multi-arch build serves both amd64 and arm64 hosts:

```sh
docker login
docker buildx build \
  --platform linux/amd64,linux/arm64 \
  -t fmlabs/geenii-toolkit:0.1.0 \
  -t fmlabs/geenii-toolkit:latest \
  --push .
```

The build compiles the Rust components to WASM, transpiles them with Jco and packages only the static output. Because that output is platform-independent, the build stage runs once, natively, on the builder's platform (`--platform=$BUILDPLATFORM`). Only the small nginx stage differs per architecture. Tag each release with its version and never move an existing version tag.

## Troubleshooting

| Symptom | Cause and fix |
|---|---|
| `pull access denied` / `manifest unknown` | The tag doesn't exist, or the repository is private: check `TOOLKIT_TAG` and run `docker login`. |
| `no matching manifest for linux/arm64` (or amd64) | The image wasn't built for the host architecture. Publish a multi-arch image (see above). |
| `bind: address already in use` | Another process uses the port. Change `TOOLKIT_PORT` in `.env`. |
| Log line `10-listen-on-ipv6-by-default.sh: info: can not modify ... (read-only file system?)` | Expected with `read_only: true` and harmless: the built-in config already listens on IPv4 and IPv6. |
| Container stays `unhealthy` | Run `docker compose logs toolkit`. With `read_only: true`, check that `/tmp` is mounted as `tmpfs`. |
| Page loads but a tool shows "Load / runtime error" | Open the browser console. A CSP violation or a wrong `.wasm` content type means a proxy rewrote headers. A 404 for `/modules/...` means the image was built without that module. |
| Works on `http://localhost` but not on a plain-HTTP IP address | Use HTTPS in production. Some browser features (such as the clipboard used by **Copy**) require a secure context. |
