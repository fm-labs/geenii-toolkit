# MCP server (proof of concept)

`hosts/mcp` is a local [Model Context Protocol](https://modelcontextprotocol.io) server that lets coding agents and other MCP clients call toolkit modules as typed tools. It is the third host next to the Wasmtime CLI and the browser SDK, and it runs the **same Jco-generated WebAssembly** as the browser apps: no processing logic is reimplemented in JavaScript.

**Status: proof of concept (MCP-0 plus the riskiest parts of MCP-1/MCP-2 from `mcp-implementation-plan.md`).** It is not published to npm; it is installed from locally built tarballs. Four modules (text, markdown, hash, base64).

## Tools

| Tool | Module | Input | Result (`structuredContent`) |
|---|---|---|---|
| `text_analyze` | text@0.2.0 | `text` (≤ 4 MiB UTF-8), `top` 0–100 (default 10) | `{bytes, scalars, graphemes, words, lines, uniqueWords, topWords[{word, count}]}` |
| `markdown_toc` | markdown@0.2.0 | `markdown` (≤ 4 MiB), `minLevel`, `maxLevel` 1–6 (defaults 1, 6) | `{entries[{level, text, anchor, line, depth, parent}], markdown, truncated}`; `parent` is `null` for top-level entries |
| `file_hash` | hash@0.1.0 | `path`, `algorithms` ⊆ sha256/sha512/blake3 (default sha256) | `{path, bytes, digests[{algorithm, hex}]}` |
| `base64_encode` | base64@0.1.0 | `input` (≤ 4 MiB), `inputEncoding` utf-8\|hex, `alphabet` standard\|url-safe, `padding` (default true), `lineLength` 0 or 4–1024 | `{base64, inputBytes}` |
| `base64_decode` | base64@0.1.0 | `base64` (≤ 4 MiB), `alphabet` standard\|url-safe\|any, `padding` optional\|required\|forbidden, `ignoreWhitespace` (default true), `output` auto\|utf-8\|hex | `{size, encoding, data, alphabet, padded, whitespace}` |
| `data_url_encode` | base64@0.1.0 | `input` (≤ 4 MiB), `inputEncoding`, `mediaType` (default text/plain;charset=utf-8 for text, application/octet-stream for hex) | `{dataUrl, mediaType, inputBytes}` |
| `data_url_decode` | base64@0.1.0 | `dataUrl` (≤ 4 MiB), `output` | `{size, encoding, data, mediaType, base64}` |
| `file_base64_encode` | base64@0.1.0 | `path` (file ≤ 3 MiB), `alphabet`, `padding`, `lineLength` | `{path, bytes, base64}` |
| `file_data_url` | base64@0.1.0 | `path` (file ≤ 3 MiB), `mediaType` (default: guessed from the extension) | `{path, bytes, mediaType, dataUrl}` |

Decoded bytes are returned in `data`: as UTF-8 text with `output: "auto"` (the default) when they are valid UTF-8 without control characters other than tab/CR/LF/FF, otherwise as lowercase hex; `output: "utf-8"` fails on invalid UTF-8. The inline (4 MiB) and file (3 MiB) limits are host limits that keep results small enough for a model's context; the module itself accepts 48 MiB. Inline base64 tools live in `src/tools/base64.ts`.

All tools are read-only (`readOnlyHint: true`) and have input and output JSON schemas. Each result also has a short text form (`content`): the JSON, the Markdown link list, or `sha256  <hex>  <path>` lines. The `file_*` tools are only offered when the server is started with `--root`.

Errors come back as tool errors (`isError: true`) whose text starts with a code: the module's own `toolkit-error` codes (`invalid-input`, `limit-exceeded`, …), plus `permission-denied`, `file-not-found`, `timeout`, `cancelled`, `module-unavailable` and `internal-error` from the host. Arguments that fail the schema come back as `Input validation error: …` without reaching a module. Messages never contain absolute host paths or stack traces.

## Build, install and run

```sh
pnpm run build                        # modules (dist/web/modules)
pnpm --dir hosts/mcp install          # host dependencies (own lockfile, separate from the root)
pnpm run mcp:stage                    # compile the host, write dist/npm/*.tgz
pnpm run test:mcp                     # stage + end-to-end tests
```

`mcp:stage` writes one npm tarball per module (`@fm-labs/geenii-toolkit-<module>`, the Jco output from `dist/web/modules/<module>/<version>/`) and one for the host (`@fm-labs/geenii-toolkit-mcp`, whose manifest pins those exact module versions). It refuses to stage when a version in `hosts/mcp/src/catalog.ts` differs from `apps/sdk/catalog.js`. To use the server elsewhere, install all four tarballs together:

```sh
mkdir ~/toolkit-mcp && cd ~/toolkit-mcp && npm init -y
npm install /path/to/geenii-toolkit/dist/npm/*.tgz
npx geenii-toolkit-mcp --help
```

Only Node.js 22+ is needed there: no Rust, Jco, Wasmtime or checkout.

Client configuration (for example Claude Code's `.mcp.json`, or any client that starts a command):

```json
{
  "mcpServers": {
    "geenii-toolkit": {
      "command": "/home/me/toolkit-mcp/node_modules/.bin/geenii-toolkit-mcp",
      "args": ["--root", "/path/to/project"]
    }
  }
}
```

Options:

| Option | Meaning |
|---|---|
| `--modules text,markdown,hash,base64` | Modules whose tools are offered (default: all). Unknown names are a usage error. |
| `--root <dir>` | Directory the file tools may read (repeatable). Relative tool paths resolve against the first root. Without it, no file tool is registered. |
| `--timeout-ms <n>` | Time limit per operation, 1–60000 (default 30000). Module loading has its own 30 s limit. |
| `--log-level error\|info\|debug` | Diagnostics on stderr (default `error`). stdout carries only MCP messages. |

Invalid options print a message on stderr and exit with status 2 before anything is served.

## How it works

```text
MCP client ─stdio─► index.ts (serveStdio) ─► server.ts (tools, zod schemas)
                                              │  validated arguments only
                                              ▼
                                         runtime.ts ── one worker_thread per module, started on first use
                                              │
                                              ▼
                                         worker.ts ── import("@fm-labs/geenii-toolkit-<module>") → api.<op>(…)
```

- **SDK:** `@modelcontextprotocol/server` 2.6.0 (the v2 line), zod 4, TypeScript 7 compiled to Node ESM. `serveStdio` serves both protocol eras: 2025 clients (`initialize`) and 2026-07-28 clients (version negotiation). Both are tested.
- **Lazy loading:** `tools/list` loads no WebAssembly. A module's worker starts on the first call of one of its tools; other modules stay unloaded.
- **Allowlist:** the worker imports only the packages written into its source (`catalog.ts`, `worker.ts`) and calls only the operations listed in `OPERATIONS`. Tool arguments never choose code.
- **Workers:** one job at a time per module, at most 16 waiting. A timeout, a client cancellation (`notifications/cancelled`) or a trap terminates that worker (the only way to stop synchronous WebAssembly) and fails the job; the next call starts a fresh worker. Replies from a replaced worker are ignored. Workers are `unref`'d, so closing stdin ends the process.
- **Files:** `file_hash`, `file_base64_encode` and `file_data_url` share one reader that resolves the path, takes its real path (following symlinks) and accepts it only if it lies under a root, compared with `path.relative` rather than a string prefix. It then opens with `O_NOFOLLOW | O_NONBLOCK`, requires a regular file, and reads at most the tool's limit (64 MiB for hashing, 3 MiB for base64). The bytes are transferred to the worker, not copied. The module never sees a path.

## Measured (macOS arm64, Node 26)

| | |
|---|---|
| Tarballs | text 122 KB, markdown 148 KB, hash 43 KB, host 8 KB |
| Installed size | 22 MB (`@modelcontextprotocol/server` 8.5 MB, zod 8.1 MB, MCP core 1.7 MB, modules 0.9 MB) |
| Connect (spawn + handshake) | ≈ 70 ms warm (260 ms first run) |
| `tools/list` | ≈ 3 ms |
| First call of a module (worker start + WASM compile) | text ≈ 19 ms, markdown ≈ 10 ms |
| Later calls (`text_analyze`, small input) | ≈ 0.3 ms median |

## What the end-to-end test proves

`hosts/mcp/tests/e2e.test.mjs` installs the tarballs into a fresh temporary directory and spawns the installed bin:

- `--help`, `--version` and invalid flags print nothing on stdout and exit 2.
- A raw 2025 handshake (`initialize`, `tools/list`, `tools/call`): every stdout line is JSON-RPC.
- With the official v2 client, both protocol eras work.
- `text_analyze` returns exactly what the Jco module returns when called directly.
- After `tools/list` no worker has started; after one text call, only text's has.
- Errors are passed through correctly: guest errors (`invalid-input`), host limits (`limit-exceeded`) and schema errors.
- `file_hash` reads files inside the root, including a symlink that stays inside. It refuses `../`, absolute paths, a symlink out of the root, a sibling directory whose name starts with the root's name, `/etc/hosts`, a missing file outside the root (no existence leak), a directory, a FIFO and a file over 64 MiB.
- `ping` and another module's call answer while 48 MiB is being hashed.
- Cancelling a running call, or hitting `--timeout-ms`, replaces the worker, and the next call succeeds.
- base64 tools: output equals Node's `Buffer` (both alphabets, padding, 76-column wrapping, all 256 byte values via hex input); decoding returns text or hex; guest `malformed-data` errors keep their byte offset; data URLs round-trip (base64 and percent-encoded); file tools stay inside the root and honor the 3 MiB limit; all calls share one worker.
- Closing the client ends the server process.

## Limits of the proof of concept

- **Not a sandbox.** The host is an ordinary Node process with the user's permissions. Worker termination bounds time, but not WebAssembly memory: the guests' own limits do that. Read-only access is enforced by the code, not by the OS. The real-path check and the open still leave a small race on parent directories.
- **Not published.** Packages are `private` with placeholder `@fm-labs/…` names; publishing, profiles and `npx -y <package>@<version>` from a registry are MCP-2.
- **Four modules.** The other modules (text normalize, inspect, image, diff, encoding, regex, markdown analyze/html) and writing tools (`--allow-write`, output files) are not wired up yet.
- No idle eviction of workers, no global limit on bytes in flight across modules, no MCP Inspector or third-party client run yet.
