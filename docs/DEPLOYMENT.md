# Distribution and independent applications

## Generated layout

After `pnpm build`:

```text
dist/
  manifest.json                       canonical + browser SHA-256 and sizes
  components/
    text/0.2.0/text.wasm              canonical WIT component for Wasmtime
    text/0.2.0/contract.wit
    inspect/0.2.0/inspect.wasm
    inspect/0.2.0/contract.wit
    image/0.2.0/image.wasm
    image/0.2.0/contract.wit
  web/
    index.html                       launcher for the microapps
    sdk/                             sdk.js, catalog.js, module-worker.js
    shared/                          ui.js, image.js, style.css
    text-analyze/                    microapp (index.html, app.js)
    text-normalize/
    image-convert/
    image-resize/
    modules/
      manifest.json                  generated browser file hashes
      text/0.2.0/
        text.js                      Jco-generated entrypoint
        *.wasm                       generated browser core modules
        *.d.ts                       generated type declarations, if emitted
        package.json                 per-module npm metadata
      inspect/0.2.0/...
      image/0.2.0/...
```

Jco output file names can vary by version. Publish entire directories, not only one guessed .wasm blob. The manifest contains byte sizes and SHA-256 for all generated module files. It is an inventory/integrity aid, not a signed manifest or automatic browser integrity check.

## Container image

`docker build -t toolkit-web .` produces an nginx image (non-root, port 8080) that serves `dist/web`; see [Docker image](DEVELOPMENT.md#docker-image) in the development guide. To run the published image `fmlabs/geenii-toolkit` on a server, follow [Deploying with Docker Compose](DOCKER-COMPOSE.md). Versioned modules are served with `Cache-Control: no-cache` because 0.1.0 is still rebuilt in place; once each release bumps its version, change the `/modules/` location in `docker/nginx.conf` to the immutable policy below. If the app sits behind another proxy, keep its CSP and `application/wasm` MIME type intact.

## Static hosting

Upload `dist/web` to any static web host to deploy the launcher and all microapps. Each microapp needs only its own folder plus `sdk/`, `shared/` and `modules/` beside it, so a single microapp can be deployed on its own by uploading those directories; the host must serve `index.html` for directory URLs. For independent apps, upload just `dist/web/modules` as `https://wasm.example.com/modules/` and host each app separately.

Serve JS as text/javascript (or application/javascript), .wasm as application/wasm, JSON as application/json. Enable CORS for generated JS, WASM and any auxiliary files when modules are hosted cross-origin. For publicly released modules with no credentials, Access-Control-Allow-Origin: * is often appropriate. For private modules, design explicit authentication/CORS rather than sending user files to the server.

Serve using HTTPS in production; keep script/worker paths same origin to the app. A restrictive CSP must allow the required worker-src, script-src (including the module CDN and 'wasm-unsafe-eval' in supporting browsers), connect-src for CDN fetches, and img-src blob: for previews; test your chosen browsers. No cross-origin isolation is required for this single-threaded implementation. Avoid arbitrary user-controlled module URLs.

Cache published versioned directories with Cache-Control: public, max-age=31536000, immutable, and never replace bytes at the same path. Give mutable app shell files short cache lifetimes. Browsers can partition caches across sites; do not assume two independently hosted SPAs share a cache or instance. This starter has no service worker/offline cache; add one if you need first-class offline availability.

## npm packaging

Each generated browser directory includes a package.json with a placeholder scope and private:true to prevent accidental publication.

```sh
cd dist/web/modules/text/0.2.0
npm pack
```

Move the tarball to your application's dependency directory, install it with npm install /path/to/tarball.tgz, and import the exported api interface from the package. Verify your bundler copies the adjacent WASM assets. Use `npm pack --dry-run` before shipping to check the file contents. For an actual publish, change @fm-labs to a scope you own, remove private only when ready, pin dependencies and review the package contents.

For the reusable SDK, copy `apps/sdk/` or turn it into your own package, leaving the three files together (the default Worker URL is relative to sdk.js, and the default module URL is `../modules/`). The default SDK uses versioned dynamic URLs, not npm's bare specifiers. Direct npm imports are an alternative: wrap them in a dedicated Worker if operations are expensive.

## Native distribution

Package the Wasmtime-based binary separately for each platform and architecture, together with the canonical component store. For example, on Linux:

```sh
cargo build --release -p toolkit-cli
mkdir -p out/bin
cp target/release/toolkit out/bin/
cp -r dist/components out/components
```

Set TOOLKIT_COMPONENT_DIR to the distributed components path or pass --components. Component files are platform-independent and can be copied to Windows/macOS/Linux without changing their bytes. The native CLI host is not platform-independent and must be compiled for the desired platform. The components export typed functions and are not WASI command executables; `wasmtime run text.wasm` is not the CLI.

## Security / release checklist

- Pin and audit dependency lockfiles after first build; keep codecs and runtime patched.
- Verify canonical artifact hashes in your deployment/update process; serve only trusted generated JS+WASM. WASM guest isolation does not make malicious host JavaScript safe.
- Do not give the components filesystem/network/environment imports just to simplify their code. Add capabilities only explicitly.
- Current CLI applies a fuel budget and per-linear-memory limit, and browser workers offer cancellation/timeouts. Host copies and total process memory are not fully bounded. Benchmark limit values with your real workload.
- Run malformed-input tests and fuzzers before accepting untrusted files in production.
- Serve static files from a trusted directory (the bundled loopback demo server is not production hardened).
- Keep application-specific user data inside the app, not in generated modules or CDN URLs.
