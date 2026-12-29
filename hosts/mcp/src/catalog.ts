// Allowlisted modules: id → exact version and npm package. The worker imports only these
// packages, through statically written import() calls; tool arguments never name code.
// Versions must match apps/sdk/catalog.js (checked by scripts/stage-mcp.mjs).
export const MODULES = {
  text: { version: "0.2.0", package: "@fm-labs/geenii-toolkit-text" },
  markdown: { version: "0.2.0", package: "@fm-labs/geenii-toolkit-markdown" },
  hash: { version: "0.1.0", package: "@fm-labs/geenii-toolkit-hash" },
  base64: { version: "0.1.0", package: "@fm-labs/geenii-toolkit-base64" },
} as const;

export type ModuleId = keyof typeof MODULES;
export const MODULE_IDS = Object.keys(MODULES) as ModuleId[];

/** Operations the host may call per module, with their argument tuples (Jco camelCase names). */
export interface Operations {
  text: { analyze: [input: string, top: number] };
  markdown: { toc: [input: string, options: { minLevel: number; maxLevel: number }] };
  hash: { digestMany: [input: Uint8Array, algorithms: string[]] };
  base64: {
    encode: [input: Uint8Array, options: { alphabet: "standard" | "url-safe"; padding: boolean; lineLength: number }];
    decode: [input: string, options: { alphabet: "standard" | "url-safe" | "any"; padding: "optional" | "required" | "forbidden"; ignoreWhitespace: boolean }];
    encodeDataUrl: [input: Uint8Array, mediaType: string];
    decodeDataUrl: [input: string];
  };
}
export const OPERATIONS: { [M in ModuleId]: readonly (keyof Operations[M])[] } = {
  text: ["analyze"],
  markdown: ["toc"],
  hash: ["digestMany"],
  base64: ["encode", "decode", "encodeDataUrl", "decodeDataUrl"],
};

export function isModuleId(value: string): value is ModuleId {
  return Object.hasOwn(MODULES, value);
}
