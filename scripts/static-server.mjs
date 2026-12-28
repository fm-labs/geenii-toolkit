// Static file server for dist/web, shared by `pnpm dev` and the browser tests.
// No upload endpoint and no file writes. Sends the same security headers as the
// nginx image (parsed from docker/security-headers.conf), so CSP problems show up
// locally instead of only in production.
import http from "node:http";
import { createReadStream, readFileSync, statSync } from "node:fs";
import { resolve, sep, extname } from "node:path";
import { fileURLToPath } from "node:url";

export const WEB_ROOT = fileURLToPath(new URL("../dist/web/", import.meta.url));
const HEADERS_CONF = fileURLToPath(new URL("../docker/security-headers.conf", import.meta.url));

const mime = {
  ".html": "text/html; charset=utf-8", ".css": "text/css; charset=utf-8",
  ".js": "text/javascript; charset=utf-8", ".json": "application/json; charset=utf-8",
  ".wasm": "application/wasm", ".png": "image/png", ".svg": "image/svg+xml",
  ".txt": "text/plain; charset=utf-8",
};

/** `add_header Name "value" always;` lines from the nginx snippet. */
export function securityHeaders(file = HEADERS_CONF) {
  const headers = {};
  for (const m of readFileSync(file, "utf8").matchAll(/^\s*add_header\s+(\S+)\s+"([^"]*)"/gm)) headers[m[1]] = m[2];
  if (!headers["Content-Security-Policy"]) throw new Error("No Content-Security-Policy in " + file);
  return headers;
}

/** Resolves to { server, url } once listening. port 0 picks a free port. */
export function startStaticServer({ root = WEB_ROOT, port = 0, hostname = "127.0.0.1" } = {}) {
  const base = resolve(root);
  const security = securityHeaders();
  const server = http.createServer((req, res) => {
    const fail = (status, msg) => { res.writeHead(status, { ...security, "Content-Type": mime[".txt"] }); res.end(msg); };
    if (!["GET", "HEAD"].includes(req.method)) return fail(405, "Method not allowed");
    let rawPath, pathname;
    try { rawPath = new URL(req.url, "http://localhost").pathname; pathname = decodeURIComponent(rawPath); }
    catch { return fail(400, "Invalid URL"); }
    if (pathname.includes("\0") || pathname.includes("\\") || rawPath.startsWith("//")) return fail(400, "Invalid path");
    let file = resolve(base, "." + pathname);
    if (file !== base && !file.startsWith(base + sep)) return fail(403, "Forbidden");
    try {
      let info = statSync(file);
      if (info.isDirectory()) {
        // Microapps live in folders; relative imports need the trailing slash.
        if (!pathname.endsWith("/")) {
          res.writeHead(301, { Location: rawPath + "/" });
          return res.end();
        }
        file = resolve(file, "index.html");
        info = statSync(file);
      }
      if (!info.isFile()) return fail(404, "Not found");
      res.writeHead(200, {
        ...security,
        "Content-Type": mime[extname(file)] ?? "application/octet-stream",
        "Content-Length": info.size,
        // Local builds may overwrite version 0.1.0 during development.
        "Cache-Control": "no-cache",
      });
      if (req.method === "HEAD") return res.end();
      createReadStream(file).on("error", () => res.destroy()).pipe(res);
    } catch { fail(404, "Not found"); }
  });
  return new Promise((ok, reject) => {
    server.once("error", reject);
    server.listen(port, hostname, () => {
      const { port: actual } = server.address();
      ok({ server, url: "http://" + hostname + ":" + actual + "/" });
    });
  });
}
