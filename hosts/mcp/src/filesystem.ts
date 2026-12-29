// Read-only file access confined to the configured roots. The guest never sees paths;
// the host reads the bytes and passes them in. Errors never echo absolute host paths.
import { constants, realpathSync, statSync } from "node:fs";
import { open, realpath } from "node:fs/promises";
import { isAbsolute, relative, resolve } from "node:path";
import { ToolError } from "./errors.js";

export class Roots {
  readonly dirs: string[];

  /** Roots must exist and be directories; they are canonicalized once at startup. */
  constructor(roots: string[]) {
    this.dirs = roots.map(r => {
      let real: string;
      try { real = realpathSync(r); } catch { throw new Error(`--root does not exist: ${r}`); }
      if (!statSync(real).isDirectory()) throw new Error(`--root is not a directory: ${r}`);
      return real;
    });
  }

  get enabled() { return this.dirs.length > 0; }

  private inside(path: string): boolean {
    return this.dirs.some(root => {
      const rel = relative(root, path);
      return rel !== "" && !rel.startsWith("..") && !isAbsolute(rel);
    });
  }

  /**
   * Reads a regular file under a root, at most maxBytes. Relative paths resolve against
   * the first root. Symlinks are followed only if the target is also under a root.
   */
  async read(path: string, maxBytes: number): Promise<Uint8Array> {
    if (!this.enabled) throw new ToolError("permission-denied", "File access is not enabled (start the server with --root).");
    if (path.includes("\0")) throw new ToolError("invalid-input", "Invalid path.");
    const candidate = resolve(this.dirs[0]!, path);
    let real: string;
    try {
      real = await realpath(candidate);
    } catch {
      // Do not reveal whether a path outside the roots exists.
      if (!this.inside(candidate)) throw new ToolError("permission-denied", "The path is outside the allowed directories.");
      throw new ToolError("file-not-found", `File not found: ${path}`);
    }
    if (!this.inside(real)) throw new ToolError("permission-denied", "The path is outside the allowed directories.");
    // O_NOFOLLOW refuses a final symlink swapped in after the check; O_NONBLOCK keeps a FIFO from blocking open.
    let handle;
    try {
      handle = await open(real, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK);
    } catch {
      throw new ToolError("permission-denied", `Cannot open: ${path}`);
    }
    try {
      const info = await handle.stat();
      if (!info.isFile()) throw new ToolError("invalid-input", `Not a regular file: ${path}`);
      if (info.size > maxBytes) throw new ToolError("limit-exceeded", `File exceeds ${maxBytes} bytes.`);
      // Read at most maxBytes + 1 even if the file grows meanwhile.
      const buffer = new Uint8Array(Math.min(info.size, maxBytes) + 1);
      let length = 0;
      for (;;) {
        const { bytesRead } = await handle.read(buffer, length, buffer.length - length, length);
        if (bytesRead === 0) break;
        length += bytesRead;
        if (length > maxBytes) throw new ToolError("limit-exceeded", `File exceeds ${maxBytes} bytes.`);
        if (length === buffer.length) break;
      }
      return buffer.subarray(0, length);
    } finally {
      await handle.close();
    }
  }
}
