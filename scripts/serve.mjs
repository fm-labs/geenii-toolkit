// Development/static server for the microapps (pnpm dev). See static-server.mjs.
import { existsSync } from "node:fs";
import { resolve } from "node:path";
import { WEB_ROOT, startStaticServer } from "./static-server.mjs";

if (!existsSync(resolve(WEB_ROOT, "index.html"))) {
  console.error("Build first with pnpm build (or pnpm build text).");
  process.exit(1);
}
const { url } = await startStaticServer({ port: Number(process.env.PORT ?? 4173) });
console.log("Toolkit microapps: " + url);
