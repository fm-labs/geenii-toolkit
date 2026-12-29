// Helpers for text results. Components report UTF-8 byte offsets; JS strings are
// indexed in UTF-16 code units, so offsets must be converted before slicing.

/**
 * Returns toIndex(byteOffset) → UTF-16 index into `str`. Calls are fastest with
 * non-decreasing offsets (a forward cursor); a smaller offset restarts from 0.
 * A lone surrogate counts as 3 bytes, like the U+FFFD it becomes in UTF-8.
 */
export function utf8Index(str) {
  let index = 0, bytes = 0;
  return function toIndex(target) {
    if (target < bytes) { index = 0; bytes = 0; }
    while (bytes < target && index < str.length) {
      const c = str.charCodeAt(index);
      if (c < 0x80) bytes += 1;
      else if (c < 0x800) bytes += 2;
      else if (c >= 0xd800 && c <= 0xdbff && index + 1 < str.length && (str.charCodeAt(index + 1) & 0xfc00) === 0xdc00) { bytes += 4; index++; }
      else bytes += 3;
      index++;
    }
    if (bytes !== target) throw new RangeError("Byte offset " + target + " is not a character boundary");
    return index;
  };
}

/** slice(startByte, endByte) on a string, using UTF-8 byte offsets. */
export function utf8Slicer(str) {
  const toIndex = utf8Index(str);
  return (start, end) => {
    const a = toIndex(start);
    return str.slice(a, toIndex(end));
  };
}
