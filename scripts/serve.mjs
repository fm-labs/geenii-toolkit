// Development/static demo server. No upload endpoint and no file writes.
import http from "node:http";
import { createReadStream, existsSync, statSync } from "node:fs";
import { resolve, sep, extname } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../dist/web/", import.meta.url));
const port = Number(process.env.PORT ?? 4173);
const hostname = "127.0.0.1";
const mime = {
  ".html": "text/html; charset=utf-8", ".css": "text/css; charset=utf-8",
  ".js": "text/javascript; charset=utf-8", ".json": "application/json; charset=utf-8",
  ".wasm": "application/wasm", ".png": "image/png", ".svg": "image/svg+xml",
  ".txt": "text/plain; charset=utf-8",
};
if (!existsSync(resolve(root, "index.html"))) {
  console.error("Build first with npm run build (or npm run build -- text).");
  process.exit(1);
}
http.createServer((req, res) => {
  const fail = (status, msg) => { res.writeHead(status, { "Content-Type": mime[".txt"] }); res.end(msg); };
  if (!["GET", "HEAD"].includes(req.method)) return fail(405, "Method not allowed");
  let rawPath, pathname;
  try { rawPath = new URL(req.url, "http://localhost").pathname; pathname = decodeURIComponent(rawPath); }
  catch { return fail(400, "Invalid URL"); }
  if (pathname.includes("\0") || pathname.includes("\\") || rawPath.startsWith("//")) return fail(400, "Invalid path");
  let file = resolve(root, "." + pathname);
  if (file !== resolve(root) && !file.startsWith(resolve(root) + sep)) return fail(403, "Forbidden");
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
      "Content-Type": mime[extname(file)] ?? "application/octet-stream",
      "Content-Length": info.size,
      // Local builds may overwrite version 0.1.0 during development.
      "Cache-Control": "no-cache",
      "X-Content-Type-Options": "nosniff",
      "Referrer-Policy": "no-referrer",
    });
    if (req.method === "HEAD") return res.end();
    createReadStream(file).on("error", () => res.destroy()).pipe(res);
  } catch { fail(404, "Not found"); }
}).listen(port, hostname, () => console.log("Toolkit microapps: http://" + hostname + ":" + port + "/"));
