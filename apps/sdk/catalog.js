// Module catalog: the single declarative description of every component, shared by
// the build pipeline (scripts/build.mjs), the browser SDK and worker, the microapps
// and the tests. The CLI, WIT packages and Cargo manifests are checked against it
// (tests/host.test.mjs "versions agree").
//
// Changing an API contract requires a new semver version and matching WIT.
//
// Each operation lists its arguments in WIT order. Argument types:
//   text           JS string (WIT string); its UTF-8 size counts toward maxBytes
//   bytes          Uint8Array (WIT list<u8>); its size counts toward maxBytes
//   int            integer number in [min, max] (WIT u8/u16/u32)
//   bool           boolean
//   enum           one of `values` (WIT enum cases as strings)
//   record         plain object with `fields` (camelCase, WIT record)
//   list           array of `of`, at most `max` items
// `optional: true` permits undefined (WIT option<T>).
//
// Operation keys are the JS names Jco generates (WIT `digest-many` → `digestMany`).
// Every operation returns result<T, toolkit-error>; the SDK exposes `error.code` and
// `error.offset` (see apps/sdk/errors.js).

const text = name => ({ name, type: "text" });
const bytes = name => ({ name, type: "bytes" });
const int = (name, min, max) => ({ name, type: "int", min, max });
const bool = name => ({ name, type: "bool" });
const oneOf = (name, values) => ({ name, type: "enum", values: Object.freeze(values) });
const record = (name, fields) => ({ name, type: "record", fields: Object.freeze(fields) });
const list = (name, of, max) => ({ name, type: "list", of, max });
const optional = spec => ({ ...spec, optional: true });

const MiB = 1024 ** 2;
const IMAGE_FORMATS = ["png", "jpeg", "webp"];
const HASH_ALGORITHMS = ["sha256", "sha512", "blake3"];
const DIFF_ALGORITHMS = ["myers", "patience", "histogram"];
const REGEX_FLAGS = record("flags", [bool("caseInsensitive"), bool("multiLine"), bool("dotMatchesNewLine")]);
const DECODE_OPTIONS = record("options", [oneOf("policy", ["strict", "replace"]), oneOf("bom", ["sniff", "remove", "keep"])]);
const CSV_READ = record("options", [int("delimiter", 1, 127), int("quote", 1, 127), bool("hasHeader"), bool("flexible")]);
const QR_OPTIONS = record("options", [oneOf("ecLevel", ["low", "medium", "quartile", "high"]), int("minVersion", 1, 40)]);
const QR_STYLE = record("style", [int("scale", 1, 64), int("quietZone", 0, 16), int("dark", 0, 4294967295), int("light", 0, 4294967295)]);
const PDF_PERMISSIONS = record("permissions", ["print", "printHighQuality", "modify", "copy", "annotate", "fillForms", "accessibility", "assemble"].map(bool));
const ENCODE_OPTIONS = record("options", [oneOf("policy", ["strict", "question-mark", "html-reference"]), bool("writeBom")]);

function deepFreeze(value) {
  if (value && typeof value === "object") {
    for (const v of Object.values(value)) deepFreeze(v);
    Object.freeze(value);
  }
  return value;
}

export const MODULES = deepFreeze({
  text: {
    version: "0.2.0", status: "stable", maxBytes: 4 * MiB,
    operations: {
      analyze: [text("input"), int("top", 0, 100)],
      normalize: [text("input"), oneOf("form", ["nfc", "nfkc"])],
    },
  },
  inspect: {
    version: "0.2.0", status: "stable", maxBytes: 64 * MiB,
    operations: {
      file: [bytes("input")],
    },
  },
  image: {
    version: "0.2.0", status: "stable", maxBytes: 32 * MiB,
    operations: {
      probe: [bytes("input")],
      convert: [bytes("input"), oneOf("target", IMAGE_FORMATS), int("quality", 1, 100)],
      resize: [bytes("input"), int("width", 1, 8192), int("height", 1, 8192), oneOf("target", IMAGE_FORMATS), int("quality", 1, 100)],
    },
  },
  hash: {
    version: "0.1.0", status: "stable", maxBytes: 64 * MiB,
    operations: {
      digest: [bytes("input"), oneOf("algorithm", HASH_ALGORITHMS)],
      digestMany: [bytes("input"), list("algorithms", oneOf("algorithm", HASH_ALGORITHMS), 3)],
      verify: [bytes("input"), oneOf("algorithm", HASH_ALGORITHMS), text("expectedHex")],
    },
  },
  diff: {
    version: "0.1.0", status: "stable", maxBytes: 4 * MiB,
    operations: {
      compare: [text("oldText"), text("newText"), record("options", [
        oneOf("granularity", ["line", "word"]), oneOf("algorithm", DIFF_ALGORITHMS),
        bool("ignoreCr"), int("maxRuns", 1, 10_000),
      ])],
      unified: [text("oldText"), text("newText"), record("options", [
        oneOf("algorithm", DIFF_ALGORITHMS), bool("ignoreCr"), int("context", 0, 100),
        text("oldLabel"), text("newLabel"),
      ])],
    },
  },
  encoding: {
    version: "0.1.0", status: "stable", maxBytes: 16 * MiB,
    operations: {
      decode: [bytes("input"), text("label"), DECODE_OPTIONS],
      encode: [text("text"), text("label"), ENCODE_OPTIONS],
      transcode: [bytes("input"), text("fromLabel"), text("toLabel"), { ...DECODE_OPTIONS, name: "decodeOptions" }, { ...ENCODE_OPTIONS, name: "encodeOptions" }],
      inspectBom: [bytes("input")],
      listEncodings: [],
    },
  },
  base64: {
    version: "0.1.0", status: "stable", maxBytes: 48 * MiB,
    operations: {
      encode: [bytes("input"), record("options", [
        oneOf("alphabet", ["standard", "url-safe"]), bool("padding"), int("lineLength", 0, 1024),
      ])],
      decode: [text("input"), record("options", [
        oneOf("alphabet", ["standard", "url-safe", "any"]), oneOf("padding", ["optional", "required", "forbidden"]),
        bool("ignoreWhitespace"),
      ])],
      encodeDataUrl: [bytes("input"), text("mediaType")],
      decodeDataUrl: [text("input")],
    },
  },
  csv: {
    version: "0.1.0", status: "stable", maxBytes: 16 * MiB,
    operations: {
      inspect: [bytes("input"), CSV_READ],
      preview: [bytes("input"), CSV_READ, int("start", 0, 4294967295), int("maxRows", 1, 500)],
      toJson: [bytes("input"), CSV_READ, record("json", [bool("pretty"), oneOf("headerNames", ["reject", "rename"])])],
      convert: [bytes("input"), CSV_READ, record("output", [
        int("delimiter", 1, 127), oneOf("quoteStyle", ["necessary", "always"]), oneOf("lineEnding", ["lf", "crlf"]),
        bool("formulaSafe"), bool("writeBom"),
      ])],
    },
  },
  qr: {
    version: "0.1.0", status: "stable", maxBytes: 4096,
    operations: {
      encode: [text("text"), QR_OPTIONS],
      svg: [text("text"), QR_OPTIONS, QR_STYLE],
      png: [text("text"), QR_OPTIONS, QR_STYLE],
    },
  },
  markdown: {
    version: "0.2.0", status: "stable", maxBytes: 4 * MiB,
    operations: {
      analyze: [text("input")],
      toHtml: [text("input"), record("options", [oneOf("rawHtml", ["escape", "drop"]), bool("gfm")])],
      toc: [text("input"), record("options", [int("minLevel", 1, 6), int("maxLevel", 1, 6)])],
    },
  },
  pdf: {
    // 64 MiB: all files of one merge together; each PDF is still at most 16 MiB (PDF_MAX_INPUT).
    version: "0.4.0", status: "stable", maxBytes: 64 * MiB,
    operations: {
      pageCount: [bytes("input")],
      split: [bytes("input"), text("ranges")],
      splitEvery: [bytes("input"), int("pagesPerPart", 1, 4294967295)],
      merge: [list("inputs", record("input", [bytes("bytes"), text("pages")]), 100)],
      // 0.3.0. entropy: 32 to 1024 bytes from crypto.getRandomValues (checked by the module).
      encrypt: [bytes("input"), record("options", [text("userPassword"), text("ownerPassword"),
        oneOf("cipher", ["aes256", "aes128"]), PDF_PERMISSIONS]), bytes("entropy")],
      // 0.4.0. Returns {bytes, method: {tag: "aes256" | "aes128" | "rc4", val?: bits},
      // openedWith: "no-password" | "user-password" | "owner-password", permissions}.
      decrypt: [bytes("input"), text("password")],
    },
  },
  regex: {
    version: "0.1.0", status: "stable", maxBytes: 4 * MiB + 72 * 1024,
    operations: {
      find: [text("input"), text("pattern"), REGEX_FLAGS, int("maxMatches", 1, 10_000)],
      replace: [text("input"), text("pattern"), REGEX_FLAGS, text("replacement"), record("options", [
        oneOf("mode", ["literal", "expand"]), int("maxReplacements", 0, 4294967295),
      ])],
    },
  },
});

export const STATUSES = Object.freeze(["stable", "experimental", "blocked"]);

export function moduleInfo(name) {
  if (typeof name !== "string" || !Object.hasOwn(MODULES, name)) throw new Error("Unknown module: " + name);
  return MODULES[name];
}
/** Cargo package of a module (convention: toolkit-<name>, core output toolkit_<name>.wasm). */
export function cratePackage(name) {
  moduleInfo(name);
  return "toolkit-" + name;
}
export function operationNames(module) {
  return Object.keys(moduleInfo(module).operations);
}
export function moduleURL(baseUrl, module) {
  const { version } = moduleInfo(module);
  const base = new URL(baseUrl);
  if (!["http:", "https:", "file:"].includes(base.protocol)) throw new Error("Unsupported module URL");
  if (!base.pathname.endsWith("/")) throw new Error("Module base URL must end in /");
  return new URL(module + "/" + version + "/" + module + ".js", base);
}
export function validateOperation(module, operation) {
  const { operations } = moduleInfo(module);
  if (typeof operation !== "string" || !Object.hasOwn(operations, operation)) {
    throw new Error("Unknown operation: " + module + "." + operation);
  }
  return operations[operation];
}

const MAX_RECORD_DEPTH = 8;

/** Bytes a string occupies as UTF-8, without allocating for long strings. */
export function utf8Length(s) {
  let n = 0;
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    if (c < 0x80) n += 1;
    else if (c < 0x800) n += 2;
    else if (c >= 0xd800 && c <= 0xdbff && i + 1 < s.length && (s.charCodeAt(i + 1) & 0xfc00) === 0xdc00) { n += 4; i++; }
    else n += 3; // BMP, or a lone surrogate (becomes U+FFFD, 3 bytes)
  }
  return n;
}

function checkValue(spec, value, path, depth, total) {
  if (value === undefined) {
    if (spec.optional) return total;
    throw new TypeError(path + " is required");
  }
  switch (spec.type) {
    case "text":
      if (typeof value !== "string") throw new TypeError(path + " must be a string");
      return total + utf8Length(value);
    case "bytes":
      if (!(value instanceof Uint8Array)) throw new TypeError(path + " must be a Uint8Array");
      return total + value.byteLength;
    case "int":
      if (!Number.isInteger(value) || value < spec.min || value > spec.max) {
        throw new RangeError(path + " must be an integer from " + spec.min + " to " + spec.max);
      }
      return total;
    case "bool":
      if (typeof value !== "boolean") throw new TypeError(path + " must be true or false");
      return total;
    case "enum":
      if (!spec.values.includes(value)) throw new RangeError(path + " must be one of: " + spec.values.join(", "));
      return total;
    case "record": {
      if (depth >= MAX_RECORD_DEPTH) throw new RangeError(path + " is nested too deeply");
      if (value === null || typeof value !== "object" || Array.isArray(value)) throw new TypeError(path + " must be an object");
      const known = new Set(spec.fields.map(f => f.name));
      for (const key of Object.keys(value)) if (!known.has(key)) throw new TypeError(path + " has unknown field " + key);
      for (const field of spec.fields) total = checkValue(field, value[field.name], path + "." + field.name, depth + 1, total);
      return total;
    }
    case "list":
      if (!Array.isArray(value)) throw new TypeError(path + " must be an array");
      if (value.length > spec.max) throw new RangeError(path + " has more than " + spec.max + " items");
      value.forEach((item, i) => { total = checkValue(spec.of, item, path + "[" + i + "]", depth + 1, total); });
      return total;
    default:
      throw new Error("Catalog error: unknown argument type " + spec.type);
  }
}

/**
 * Validate a call against the catalog before it crosses into a worker.
 * Returns the total input bytes (all text and byte arguments together).
 */
export function validateArgs(module, operation, args) {
  const specs = validateOperation(module, operation);
  if (!Array.isArray(args)) throw new TypeError("args must be an array");
  if (args.length !== specs.length) {
    throw new TypeError(module + "." + operation + " takes " + specs.length + " arguments (" + specs.map(s => s.name).join(", ") + ")");
  }
  let total = 0;
  specs.forEach((spec, i) => { total = checkValue(spec, args[i], spec.name, 0, total); });
  const { maxBytes } = moduleInfo(module);
  if (total > maxBytes) throw new RangeError("Input exceeds module byte limit (" + total + " > " + maxBytes + " bytes)");
  return total;
}
