// MCP server factory: registers semantic tools for the enabled modules only. No WASM is
// loaded here; a module's worker starts on the first call of one of its tools.
import { McpServer } from "@modelcontextprotocol/server";
import * as z from "zod/v4";
import type { Config } from "./config.js";
import { VERSION } from "./config.js";
import { ToolError, errorResult } from "./errors.js";
import type { Roots } from "./filesystem.js";
import type { ModuleRuntime } from "./runtime.js";
import { registerBase64Tools } from "./tools/base64.js";

const MiB = 1024 * 1024;
const TEXT_MAX_BYTES = 4 * MiB; // text and markdown guest limit
const HASH_MAX_BYTES = 64 * MiB;
const READ_ONLY = { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false };

function checkText(value: string, name: string) {
  if (Buffer.byteLength(value, "utf8") > TEXT_MAX_BYTES) throw new ToolError("limit-exceeded", `${name} exceeds ${TEXT_MAX_BYTES} bytes (UTF-8).`);
}

const TextAnalysis = z.object({
  bytes: z.number().int().describe("UTF-8 bytes"),
  scalars: z.number().int().describe("Unicode scalar values"),
  graphemes: z.number().int().describe("User-perceived characters (extended grapheme clusters)"),
  words: z.number().int(),
  lines: z.number().int(),
  uniqueWords: z.number().int(),
  topWords: z.array(z.object({ word: z.string(), count: z.number().int() })),
});

const TocResult = z.object({
  entries: z.array(z.object({
    level: z.number().int().min(1).max(6),
    text: z.string(),
    anchor: z.string().describe("GitHub-style anchor, without '#'"),
    line: z.number().int().describe("1-based line of the heading"),
    depth: z.number().int().describe("0 for top-level entries"),
    parent: z.number().int().nullable().describe("Index of the parent entry, or null"),
  })),
  markdown: z.string().describe("Nested Markdown list of [text](#anchor) links"),
  truncated: z.boolean().describe("More than 2000 headings; the rest are left out"),
});

const HashResult = z.object({
  path: z.string(),
  bytes: z.number().int(),
  digests: z.array(z.object({ algorithm: z.enum(["sha256", "sha512", "blake3"]), hex: z.string() })),
});

export function createServer(config: Config, runtime: ModuleRuntime, roots: Roots): McpServer {
  const server = new McpServer({ name: "geenii-toolkit", version: VERSION });
  const enabled = new Set(config.modules);

  if (enabled.has("text")) {
    server.registerTool("text_analyze", {
      title: "Analyze text",
      description: "Unicode-aware text statistics: UTF-8 bytes, scalar values, grapheme clusters, words, lines, unique words and the most frequent words (case-folded). Input at most 4 MiB of UTF-8.",
      inputSchema: z.object({
        text: z.string().describe("The text to analyze"),
        top: z.number().int().min(0).max(100).default(10).describe("How many of the most frequent words to return"),
      }).strict(),
      outputSchema: TextAnalysis,
      annotations: READ_ONLY,
    }, async ({ text, top }, ctx) => {
      try {
        checkText(text, "text");
        const result = TextAnalysis.parse(await runtime.run("text", "analyze", [text, top], { signal: ctx.mcpReq.signal }));
        return { structuredContent: result, content: [{ type: "text", text: JSON.stringify(result) }] };
      } catch (e) { return errorResult(e); }
    });
  }

  if (enabled.has("markdown")) {
    server.registerTool("markdown_toc", {
      title: "Markdown table of contents",
      description: "Builds the table of contents of a Markdown document from its headings (CommonMark + GFM; headings in code blocks are ignored). Returns the tree as entries with GitHub-style anchors and as a nested Markdown link list ready to paste. Input at most 4 MiB.",
      inputSchema: z.object({
        markdown: z.string().describe("The Markdown document"),
        minLevel: z.number().int().min(1).max(6).default(1).describe("Shallowest heading level to include"),
        maxLevel: z.number().int().min(1).max(6).default(6).describe("Deepest heading level to include"),
      }).strict(),
      outputSchema: TocResult,
      annotations: READ_ONLY,
    }, async ({ markdown, minLevel, maxLevel }, ctx) => {
      try {
        checkText(markdown, "markdown");
        const raw = await runtime.run("markdown", "toc", [markdown, { minLevel, maxLevel }], { signal: ctx.mcpReq.signal }) as {
          entries: { parent?: number }[]; markdown: string; truncated: boolean;
        };
        // WIT option<u32> arrives as undefined; JSON needs null.
        const result = TocResult.parse({ ...raw, entries: raw.entries.map(e => ({ ...e, parent: e.parent ?? null })) });
        const text = result.entries.length ? result.markdown : "No headings in the selected range.";
        return { structuredContent: result, content: [{ type: "text", text }] };
      } catch (e) { return errorResult(e); }
    });
  }

  if (enabled.has("hash") && roots.enabled) {
    server.registerTool("file_hash", {
      title: "Hash a file",
      description: "Computes SHA-256, SHA-512 and/or BLAKE3 digests of a local file (at most 64 MiB) inside the directories the server was started with (--root). Relative paths are resolved against the first root. Read-only.",
      inputSchema: z.object({
        path: z.string().min(1).describe("File path, relative to the first allowed directory or absolute inside one"),
        algorithms: z.array(z.enum(["sha256", "sha512", "blake3"])).min(1).max(3).default(["sha256"]),
      }).strict(),
      outputSchema: HashResult,
      annotations: READ_ONLY,
    }, async ({ path, algorithms }, ctx) => {
      try {
        const bytes = await roots.read(path, HASH_MAX_BYTES);
        const size = bytes.byteLength;
        // The buffer is transferred to the worker, not copied.
        const digests = await runtime.run("hash", "digestMany", [bytes, [...new Set(algorithms)]], {
          signal: ctx.mcpReq.signal, transfer: [bytes.buffer as ArrayBuffer],
        }) as { algorithm: "sha256" | "sha512" | "blake3"; hex: string }[];
        const result = HashResult.parse({ path, bytes: size, digests: digests.map(({ algorithm, hex }) => ({ algorithm, hex })) });
        return { structuredContent: result, content: [{ type: "text", text: result.digests.map(d => `${d.algorithm}  ${d.hex}  ${path}`).join("\n") }] };
      } catch (e) { return errorResult(e); }
    });
  }

  if (enabled.has("base64")) registerBase64Tools(server, runtime, roots);

  return server;
}
