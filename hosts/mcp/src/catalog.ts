// Allowlisted modules: id → exact version and npm package. The worker imports only these
// packages, through statically written import() calls; tool arguments never name code.
// Versions must match apps/sdk/catalog.js (checked by scripts/stage-mcp.mjs).
export const MODULES = {
  text: { version: "0.2.0", package: "@fm-labs/geenii-toolkit-text" },
  markdown: { version: "0.2.0", package: "@fm-labs/geenii-toolkit-markdown" },
  hash: { version: "0.1.0", package: "@fm-labs/geenii-toolkit-hash" },
} as const;

export type ModuleId = keyof typeof MODULES;
export const MODULE_IDS = Object.keys(MODULES) as ModuleId[];

/** Operations the host may call per module, with their argument tuples (Jco camelCase names). */
export interface Operations {
  text: { analyze: [input: string, top: number] };
  markdown: { toc: [input: string, options: { minLevel: number; maxLevel: number }] };
  hash: { digestMany: [input: Uint8Array, algorithms: string[]] };
}
export const OPERATIONS: { [M in ModuleId]: readonly (keyof Operations[M])[] } = {
  text: ["analyze"],
  markdown: ["toc"],
  hash: ["digestMany"],
};

export function isModuleId(value: string): value is ModuleId {
  return Object.hasOwn(MODULES, value);
}
