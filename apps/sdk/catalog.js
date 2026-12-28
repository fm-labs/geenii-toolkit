// The same catalog is consumed by the build pipeline and browser SDK.
// Changing an API contract requires a new semver version and matching WIT.
export const MODULES = Object.freeze({
  text: Object.freeze({ version: "0.1.0", operations: Object.freeze(["analyze", "normalize"]), maxBytes: 4 * 1024 ** 2 }),
  inspect: Object.freeze({ version: "0.1.0", operations: Object.freeze(["file"]), maxBytes: 64 * 1024 ** 2 }),
  image: Object.freeze({ version: "0.1.0", operations: Object.freeze(["probe", "convert", "resize"]), maxBytes: 32 * 1024 ** 2 }),
});
export function moduleInfo(name) {
  if (!Object.hasOwn(MODULES, name)) throw new Error("Unknown module: " + name);
  return MODULES[name];
}
export function moduleURL(baseUrl, module) {
  const { version } = moduleInfo(module);
  const base = new URL(baseUrl);
  if (!["http:", "https:", "file:"].includes(base.protocol)) throw new Error("Unsupported module URL");
  if (!base.pathname.endsWith("/")) throw new Error("Module base URL must end in /");
  return new URL(module + "/" + version + "/" + module + ".js", base);
}
export function validateOperation(module, operation) {
  if (!moduleInfo(module).operations.includes(operation)) {
    throw new Error("Unknown operation: " + module + "." + operation);
  }
}
