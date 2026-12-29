// Every module's version is written in four places. This check keeps them equal:
//   apps/sdk/catalog.js                  MODULES.<m>.version   (the reference)
//   crates/<m>/wit/world.wit             package toolkit:<m>@<version>; world <m>
//   crates/<m>/Cargo.toml                version (or the workspace version)
//   hosts/cli/src/modules/<m>.rs         pub const VERSION: &str = "<version>";
// Used by scripts/build.mjs (refuses to build on mismatch) and tests/host.test.mjs.
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { MODULES } from "../apps/sdk/catalog.js";

function workspaceVersion(root) {
  const toml = readFileSync(join(root, "Cargo.toml"), "utf8");
  const section = toml.split(/^\[workspace\.package\]\s*$/m)[1]?.split(/^\[/m)[0] ?? "";
  return section.match(/^version\s*=\s*"([^"]+)"/m)?.[1];
}

/** Returns a list of human-readable problems; empty when everything agrees. */
export function checkVersions(root) {
  const problems = [];
  const wsVersion = workspaceVersion(root);
  const members = readFileSync(join(root, "Cargo.toml"), "utf8");
  for (const [name, { version }] of Object.entries(MODULES)) {
    const crateDir = join(root, "crates", name);
    const witFile = join(crateDir, "wit", "world.wit");
    if (!existsSync(witFile)) { problems.push(name + ": missing " + witFile); continue; }
    const wit = readFileSync(witFile, "utf8");
    const pkg = wit.match(/^\s*package\s+([\w-]+):([\w-]+)@([^;\s]+)\s*;/m);
    if (!pkg) problems.push(name + ": no package line in world.wit");
    else {
      if (pkg[1] !== "toolkit" || pkg[2] !== name) problems.push(name + ": WIT package is " + pkg[1] + ":" + pkg[2] + ", expected toolkit:" + name);
      if (pkg[3] !== version) problems.push(name + ": WIT version " + pkg[3] + " != catalog " + version);
    }
    if (!new RegExp("^\\s*world\\s+" + name + "\\s*\\{", "m").test(wit)) problems.push(name + ": world.wit has no `world " + name + "`");

    const cargo = readFileSync(join(crateDir, "Cargo.toml"), "utf8");
    const own = cargo.match(/^version\s*=\s*"([^"]+)"/m)?.[1];
    const crateVersion = own ?? (/^version\.workspace\s*=\s*true/m.test(cargo) ? wsVersion : undefined);
    if (crateVersion !== version) problems.push(name + ": Cargo version " + crateVersion + " != catalog " + version);
    if (!cargo.includes('name = "toolkit-' + name + '"')) problems.push(name + ": Cargo package must be toolkit-" + name);
    if (!members.includes('"crates/' + name + '"')) problems.push(name + ": crates/" + name + " is not a workspace member");

    const cli = join(root, "hosts", "cli", "src", "modules", name + ".rs");
    if (!existsSync(cli)) { problems.push(name + ": no CLI module " + cli); continue; }
    const cliVersion = readFileSync(cli, "utf8").match(/pub const VERSION: &str = "([^"]+)";/)?.[1];
    if (cliVersion !== version) problems.push(name + ": CLI VERSION " + cliVersion + " != catalog " + version);
  }
  return problems;
}
