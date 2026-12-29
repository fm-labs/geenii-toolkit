// base64 module tools: RFC 4648 base64 and RFC 2397 data: URLs. The codec runs in the
// Jco-generated module; the host only converts between JSON strings and bytes.
import type { McpServer } from "@modelcontextprotocol/server";
import * as z from "zod/v4";
import { ToolError, errorResult } from "../errors.js";
import type { Roots } from "../filesystem.js";
import type { ModuleRuntime } from "../runtime.js";

const MiB = 1024 * 1024;
/** Inline string arguments (text, hex, base64, data URLs): results go back into a model's context. */
const INLINE_MAX_BYTES = 4 * MiB;
/** Files to encode: 3 MiB encodes to 4 MiB of base64. The module itself allows 48 MiB. */
const FILE_MAX_BYTES = 3 * MiB;
const READ_ONLY = { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false };

type Alphabet = "standard" | "url-safe";
const AlphabetSchema = z.enum(["standard", "url-safe"]);
const InputEncoding = z.enum(["utf-8", "hex"]).default("utf-8")
  .describe("How `input` is given: utf-8 text (encoded as UTF-8 bytes) or hexadecimal bytes (whitespace ignored)");
const OutputEncoding = z.enum(["auto", "utf-8", "hex"]).default("auto")
  .describe("How to return the decoded bytes: auto = UTF-8 text when it is valid, printable UTF-8, otherwise hex; utf-8 = fail on invalid UTF-8");

function checkInline(value: string, name: string) {
  if (Buffer.byteLength(value, "utf8") > INLINE_MAX_BYTES) throw new ToolError("limit-exceeded", `${name} exceeds ${INLINE_MAX_BYTES} bytes (UTF-8).`);
}

function toBytes(input: string, encoding: "utf-8" | "hex"): Uint8Array {
  checkInline(input, "input");
  if (encoding === "utf-8") return new TextEncoder().encode(input);
  const hex = input.replace(/\s+/g, "");
  const bad = hex.search(/[^0-9a-fA-F]/);
  if (bad >= 0) throw new ToolError("invalid-input", `input is not hexadecimal: unexpected character at hex digit ${bad}.`);
  if (hex.length % 2) throw new ToolError("invalid-input", "input has an odd number of hex digits.");
  return new Uint8Array(Buffer.from(hex, "hex"));
}

const utf8 = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
// C0 controls other than tab, LF, FF and CR, and DEL, make "auto" choose hex.
const CONTROL = /[\u0000-\u0008\u000b\u000e-\u001f\u007f]/;

function represent(bytes: Uint8Array, as: "auto" | "utf-8" | "hex"): { encoding: "utf-8" | "hex"; data: string } {
  if (as !== "hex") {
    let text: string | undefined;
    try { text = utf8.decode(bytes); } catch { /* not UTF-8 */ }
    if (text !== undefined && (as === "utf-8" || !CONTROL.test(text))) return { encoding: "utf-8", data: text };
    if (as === "utf-8") throw new ToolError("invalid-input", "The decoded bytes are not valid UTF-8; use output: \"hex\".");
  }
  return { encoding: "hex", data: Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength).toString("hex") };
}

/** Transfer list for a fresh Uint8Array that owns its whole buffer. */
const transferOf = (bytes: Uint8Array) => (bytes.byteOffset === 0 && bytes.byteLength === bytes.buffer.byteLength ? [bytes.buffer as ArrayBuffer] : []);

const Decoded = {
  size: z.number().int().describe("Number of decoded bytes"),
  encoding: z.enum(["utf-8", "hex"]).describe("How `data` represents the bytes"),
  data: z.string().describe("The decoded bytes as UTF-8 text or lowercase hex"),
};

const EncodeResult = z.object({
  base64: z.string(),
  inputBytes: z.number().int().describe("Number of bytes encoded"),
});
const DecodeResult = z.object({
  ...Decoded,
  alphabet: AlphabetSchema.describe("The alphabet the input used (standard when it has none of + / - _)"),
  padded: z.boolean().describe("The input ended with '=' padding"),
  whitespace: z.number().int().describe("Whitespace characters skipped"),
});
const DataUrlResult = z.object({
  dataUrl: z.string(),
  mediaType: z.string(),
  inputBytes: z.number().int(),
});
const ParsedDataUrl = z.object({
  ...Decoded,
  mediaType: z.string().describe("Media type as written, or the RFC 2397 default text/plain;charset=US-ASCII"),
  base64: z.boolean().describe("The payload was ';base64' (otherwise it was percent-encoded)"),
});
const FileEncodeResult = z.object({
  path: z.string(),
  bytes: z.number().int(),
  base64: z.string(),
});
const FileDataUrlResult = z.object({
  path: z.string(),
  bytes: z.number().int(),
  mediaType: z.string(),
  dataUrl: z.string(),
});

const MEDIA_TYPES: Record<string, string> = {
  png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif", webp: "image/webp",
  avif: "image/avif", svg: "image/svg+xml", ico: "image/x-icon", bmp: "image/bmp",
  pdf: "application/pdf", json: "application/json", wasm: "application/wasm", zip: "application/zip",
  txt: "text/plain;charset=utf-8", md: "text/markdown;charset=utf-8", csv: "text/csv;charset=utf-8",
  html: "text/html;charset=utf-8", css: "text/css;charset=utf-8", js: "text/javascript;charset=utf-8",
  mp3: "audio/mpeg", wav: "audio/wav", ogg: "audio/ogg", mp4: "video/mp4", webm: "video/webm",
  woff: "font/woff", woff2: "font/woff2", ttf: "font/ttf", otf: "font/otf",
};
function guessMediaType(path: string): string {
  const ext = /\.([A-Za-z0-9]+)$/.exec(path)?.[1]?.toLowerCase();
  return (ext && MEDIA_TYPES[ext]) || "";
}
/** The media type actually written into "data:<type>;base64,...". */
const mediaTypeOf = (dataUrl: string) => dataUrl.slice(5, dataUrl.indexOf(";base64,"));

const mediaTypeArg = z.string().max(255).optional()
  .describe("Media type such as image/png or text/plain;charset=utf-8 (type/subtype with optional ;name=value parameters)");
const encodeOptions = {
  alphabet: AlphabetSchema.default("standard").describe("standard (+ /) or url-safe (- _), RFC 4648"),
  padding: z.boolean().default(true).describe("Append '=' padding"),
  lineLength: z.union([z.literal(0), z.number().int().min(4).max(1024)]).default(0)
    .describe("Insert a newline after every N characters (76: MIME, 64: PEM); 0 = one line"),
};

export function registerBase64Tools(server: McpServer, runtime: ModuleRuntime, roots: Roots) {
  server.registerTool("base64_encode", {
    title: "Base64-encode",
    description: "Encodes text (as UTF-8) or hex bytes as base64 (RFC 4648, standard or URL-safe alphabet, optional padding and line wrapping). Input at most 4 MiB.",
    inputSchema: z.object({
      input: z.string().describe("The text, or hex bytes, to encode"),
      inputEncoding: InputEncoding,
      ...encodeOptions,
    }).strict(),
    outputSchema: EncodeResult,
    annotations: READ_ONLY,
  }, async ({ input, inputEncoding, alphabet, padding, lineLength }, ctx) => {
    try {
      const bytes = toBytes(input, inputEncoding);
      const inputBytes = bytes.byteLength;
      const base64 = await runtime.run("base64", "encode", [bytes, { alphabet: alphabet as Alphabet, padding, lineLength }], {
        signal: ctx.mcpReq.signal, transfer: transferOf(bytes),
      }) as string;
      const result = EncodeResult.parse({ base64, inputBytes });
      return { structuredContent: result, content: [{ type: "text", text: base64 }] };
    } catch (e) { return errorResult(e); }
  });

  server.registerTool("base64_decode", {
    title: "Base64-decode",
    description: "Decodes base64 (RFC 4648) strictly: reports the byte offset of the first invalid character, wrong padding or non-canonical trailing bits. Returns the bytes as UTF-8 text when they are printable UTF-8, otherwise as hex. Input at most 4 MiB.",
    inputSchema: z.object({
      base64: z.string().describe("The base64 text"),
      alphabet: z.enum(["standard", "url-safe", "any"]).default("any").describe("Accepted alphabet; any = either one, but not both mixed"),
      padding: z.enum(["optional", "required", "forbidden"]).default("optional").describe("optional: '=' may be absent, but if present must be exact"),
      ignoreWhitespace: z.boolean().default(true).describe("Skip spaces, tabs and line breaks anywhere in the input"),
      output: OutputEncoding,
    }).strict(),
    outputSchema: DecodeResult,
    annotations: READ_ONLY,
  }, async ({ base64, alphabet, padding, ignoreWhitespace, output }, ctx) => {
    try {
      checkInline(base64, "base64");
      const raw = await runtime.run("base64", "decode", [base64, { alphabet, padding, ignoreWhitespace }], { signal: ctx.mcpReq.signal }) as {
        bytes: Uint8Array; alphabet: Alphabet; padded: boolean; whitespace: number;
      };
      const result = DecodeResult.parse({
        size: raw.bytes.byteLength, ...represent(raw.bytes, output),
        alphabet: raw.alphabet, padded: raw.padded, whitespace: raw.whitespace,
      });
      return { structuredContent: result, content: [{ type: "text", text: result.data }] };
    } catch (e) { return errorResult(e); }
  });

  server.registerTool("data_url_encode", {
    title: "Make a data: URL",
    description: "Builds a data:<media-type>;base64,<payload> URL (RFC 2397) from text (as UTF-8) or hex bytes. The media type defaults to text/plain;charset=utf-8 for text and application/octet-stream for hex. Input at most 4 MiB.",
    inputSchema: z.object({
      input: z.string().describe("The text, or hex bytes, to embed"),
      inputEncoding: InputEncoding,
      mediaType: mediaTypeArg,
    }).strict(),
    outputSchema: DataUrlResult,
    annotations: READ_ONLY,
  }, async ({ input, inputEncoding, mediaType }, ctx) => {
    try {
      const bytes = toBytes(input, inputEncoding);
      const inputBytes = bytes.byteLength;
      const type = mediaType ?? (inputEncoding === "utf-8" ? "text/plain;charset=utf-8" : "");
      const dataUrl = await runtime.run("base64", "encodeDataUrl", [bytes, type], {
        signal: ctx.mcpReq.signal, transfer: transferOf(bytes),
      }) as string;
      const result = DataUrlResult.parse({ dataUrl, mediaType: mediaTypeOf(dataUrl), inputBytes });
      return { structuredContent: result, content: [{ type: "text", text: dataUrl }] };
    } catch (e) { return errorResult(e); }
  });

  server.registerTool("data_url_decode", {
    title: "Parse a data: URL",
    description: "Parses a data: URL (RFC 2397, WHATWG fetch rules): returns its media type and payload. Base64 payloads are decoded forgivingly, others are percent-decoded. The bytes come back as UTF-8 text when printable, otherwise as hex. Input at most 4 MiB.",
    inputSchema: z.object({
      dataUrl: z.string().describe("The data: URL"),
      output: OutputEncoding,
    }).strict(),
    outputSchema: ParsedDataUrl,
    annotations: READ_ONLY,
  }, async ({ dataUrl, output }, ctx) => {
    try {
      checkInline(dataUrl, "dataUrl");
      const raw = await runtime.run("base64", "decodeDataUrl", [dataUrl], { signal: ctx.mcpReq.signal }) as {
        mediaType: string; base64: boolean; bytes: Uint8Array;
      };
      const result = ParsedDataUrl.parse({ size: raw.bytes.byteLength, ...represent(raw.bytes, output), mediaType: raw.mediaType, base64: raw.base64 });
      return { structuredContent: result, content: [{ type: "text", text: `${result.mediaType} (${result.size} bytes, ${result.encoding}):\n${result.data}` }] };
    } catch (e) { return errorResult(e); }
  });

  if (!roots.enabled) return;

  server.registerTool("file_base64_encode", {
    title: "Base64-encode a file",
    description: "Encodes a local file (at most 3 MiB) as base64, inside the directories the server was started with (--root). Relative paths are resolved against the first root. Read-only.",
    inputSchema: z.object({
      path: z.string().min(1).describe("File path, relative to the first allowed directory or absolute inside one"),
      ...encodeOptions,
    }).strict(),
    outputSchema: FileEncodeResult,
    annotations: READ_ONLY,
  }, async ({ path, alphabet, padding, lineLength }, ctx) => {
    try {
      const bytes = await roots.read(path, FILE_MAX_BYTES);
      const size = bytes.byteLength;
      const base64 = await runtime.run("base64", "encode", [bytes, { alphabet: alphabet as Alphabet, padding, lineLength }], {
        signal: ctx.mcpReq.signal, transfer: [bytes.buffer as ArrayBuffer],
      }) as string;
      const result = FileEncodeResult.parse({ path, bytes: size, base64 });
      return { structuredContent: result, content: [{ type: "text", text: base64 }] };
    } catch (e) { return errorResult(e); }
  });

  server.registerTool("file_data_url", {
    title: "File as data: URL",
    description: "Encodes a local file (at most 3 MiB) as a data:<media-type>;base64,... URL, inside the directories the server was started with (--root). Without mediaType, it is guessed from the file extension (application/octet-stream if unknown). Read-only.",
    inputSchema: z.object({
      path: z.string().min(1).describe("File path, relative to the first allowed directory or absolute inside one"),
      mediaType: mediaTypeArg,
    }).strict(),
    outputSchema: FileDataUrlResult,
    annotations: READ_ONLY,
  }, async ({ path, mediaType }, ctx) => {
    try {
      const bytes = await roots.read(path, FILE_MAX_BYTES);
      const size = bytes.byteLength;
      const dataUrl = await runtime.run("base64", "encodeDataUrl", [bytes, mediaType ?? guessMediaType(path)], {
        signal: ctx.mcpReq.signal, transfer: [bytes.buffer as ArrayBuffer],
      }) as string;
      const result = FileDataUrlResult.parse({ path, bytes: size, mediaType: mediaTypeOf(dataUrl), dataUrl });
      return { structuredContent: result, content: [{ type: "text", text: dataUrl }] };
    } catch (e) { return errorResult(e); }
  });
}
