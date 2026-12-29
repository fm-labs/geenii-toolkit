// One worker per module. Loads the module's generated bindings on first use and
// runs operations; arguments were already validated by the SDK and are re-checked here.
import { moduleURL, validateArgs } from "./catalog.js";
import { ToolkitError, serializeError } from "./errors.js";

const loaded = new Map();
async function load(module, baseUrl) {
  const url = moduleURL(baseUrl, module).href;
  if (!loaded.has(url)) {
    self.postMessage({ status: "loading" });
    const promise = import(url).then(m => {
      if (!m.api) throw new Error("Generated module has no api export");
      self.postMessage({ status: "ready" });
      return m.api;
    }).catch(e => {
      loaded.delete(url);
      self.postMessage({ status: "error" });
      throw new ToolkitError("Could not load " + module + ". Build the module or check the CDN URL/CORS. " + (e?.message ?? e), { kind: "load" });
    });
    loaded.set(url, promise);
  }
  return loaded.get(url);
}

/**
 * Buffers of typed arrays in a result that can be transferred without copying.
 * Only arrays that own their whole buffer qualify: a view into a larger buffer
 * (for example WASM memory) must be copied, never detached.
 */
function transferables(value, out = new Set(), depth = 0) {
  if (depth > 8 || value === null || typeof value !== "object") return out;
  if (ArrayBuffer.isView(value)) {
    if (value.buffer instanceof ArrayBuffer && value.byteOffset === 0 && value.byteLength === value.buffer.byteLength) out.add(value.buffer);
    return out;
  }
  for (const v of Array.isArray(value) ? value : Object.values(value)) transferables(v, out, depth + 1);
  return out;
}

self.addEventListener("message", async ({ data }) => {
  const { id, module, operation, args, baseUrl } = data;
  try {
    try { validateArgs(module, operation, args); }
    catch (e) { throw new ToolkitError(e.message, { kind: "argument" }); }
    const api = await load(module, baseUrl);
    const result = await api[operation](...args);
    self.postMessage({ id, ok: true, result }, [...transferables(result)]);
  } catch (e) {
    self.postMessage({ id, ok: false, error: serializeError(e) });
  }
});
