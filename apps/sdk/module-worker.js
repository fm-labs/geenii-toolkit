import { moduleURL, validateOperation } from "./catalog.js";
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
      throw new Error("Could not load " + module + ". Build the module or check the CDN URL/CORS. " + e.message);
    });
    loaded.set(url, promise);
  }
  return loaded.get(url);
}
function describeError(e) {
  if (typeof e?.payload === "string") return e.payload;
  if (typeof e?.message === "string") return e.message;
  return String(e);
}
self.addEventListener("message", async ({ data }) => {
  const { id, module, operation, args, baseUrl } = data;
  try {
    validateOperation(module, operation);
    const api = await load(module, baseUrl);
    const result = await api[operation](...args);
    const transfer = result instanceof Uint8Array && result.buffer instanceof ArrayBuffer ? [result.buffer] : [];
    self.postMessage({ id, ok: true, result }, transfer);
  } catch (e) {
    self.postMessage({ id, ok: false, error: describeError(e) });
  }
});
