// A small GIF writer for screenshots of flat UI, so recording the demo needs no
// extra package. One palette for all frames; each frame stores only the
// rectangle that changed, with unchanged pixels transparent.
import { inflateSync } from "node:zlib";

/** Decodes an 8-bit RGB or RGBA PNG, as Playwright writes them, to 0xRRGGBB pixels. */
export function decodePng(png) {
  const width = png.readUInt32BE(16);
  const height = png.readUInt32BE(20);
  const depth = png[24];
  const type = png[25];
  if (depth !== 8 || (type !== 2 && type !== 6) || png[28] !== 0) throw new Error("Unsupported PNG format");
  const bytes = type === 6 ? 4 : 3;
  const parts = [];
  for (let at = 8; at < png.length; at += png.readUInt32BE(at) + 12) {
    if (png.toString("latin1", at + 4, at + 8) === "IDAT") parts.push(png.subarray(at + 8, at + 8 + png.readUInt32BE(at)));
  }
  const raw = inflateSync(Buffer.concat(parts));
  const stride = width * bytes;
  const pixels = new Uint32Array(width * height);
  let above = new Uint8Array(stride);
  for (let y = 0; y < height; y += 1) {
    const start = y * (stride + 1);
    const filter = raw[start];
    const row = raw.subarray(start + 1, start + 1 + stride);
    for (let i = 0; i < stride; i += 1) {
      const a = i >= bytes ? row[i - bytes] : 0;
      const b = above[i];
      const c = i >= bytes ? above[i - bytes] : 0;
      if (filter === 1) row[i] += a;
      else if (filter === 2) row[i] += b;
      else if (filter === 3) row[i] += (a + b) >> 1;
      else if (filter === 4) {
        const p = a + b - c;
        const pa = Math.abs(p - a);
        const pb = Math.abs(p - b);
        const pc = Math.abs(p - c);
        row[i] += pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
      }
    }
    for (let x = 0; x < width; x += 1) {
      const i = x * bytes;
      pixels[y * width + x] = (row[i] << 16) | (row[i + 1] << 8) | row[i + 2];
    }
    above = row;
  }
  return { width, height, pixels };
}

const distance = (a, b) =>
  ((a >> 16) - (b >> 16)) ** 2 + (((a >> 8) & 255) - ((b >> 8) & 255)) ** 2 + ((a & 255) - (b & 255)) ** 2;

/** Up to 255 colors: the most used first, skipping ones close to a color already
 * taken. The large flat areas keep their exact color, so nothing bands. */
function buildPalette(frames) {
  const counts = new Map();
  for (const { pixels } of frames) for (const color of pixels) counts.set(color, (counts.get(color) ?? 0) + 1);
  const colors = [...counts].sort((a, b) => b[1] - a[1]).map(([color]) => color);
  for (let gap = 2; ; gap += 2) {
    const palette = [];
    for (const color of colors) {
      if (palette.every((taken) => distance(taken, color) >= gap * gap)) palette.push(color);
      if (palette.length > 255) break;
    }
    if (palette.length <= 255) return { palette, colors };
  }
}

/** GIF's variable-width LZW, 8-bit pixels. */
function lzw(indexes) {
  const out = [];
  let bits = 0;
  let held = 0;
  let size = 9;
  let next = 258;
  let table = new Map();
  const write = (code) => {
    held |= code << bits;
    for (bits += size; bits >= 8; bits -= 8) {
      out.push(held & 255);
      held >>>= 8;
    }
  };
  write(256);
  let prefix = indexes[0];
  for (let i = 1; i < indexes.length; i += 1) {
    const step = (prefix << 8) | indexes[i];
    const known = table.get(step);
    if (known !== undefined) {
      prefix = known;
      continue;
    }
    write(prefix);
    if (next === 4096) {
      write(256);
      table = new Map();
      next = 258;
      size = 9;
    } else {
      if (next === 1 << size) size += 1;
      table.set(step, next);
      next += 1;
    }
    prefix = indexes[i];
  }
  write(prefix);
  write(257);
  if (bits > 0) out.push(held & 255);
  return Buffer.from(out);
}

const u16 = (...values) => Buffer.from(values.flatMap((value) => [value & 255, value >> 8]));

/** `frames`: [{ width, height, pixels, ms }]. Loops forever. */
export function encodeGif(frames) {
  const { width, height } = frames[0];
  const { palette, colors } = buildPalette(frames);
  const nearest = new Map(
    colors.map((color) => {
      let best = 0;
      for (let i = 1; i < palette.length; i += 1) if (distance(palette[i], color) < distance(palette[best], color)) best = i;
      return [color, best];
    }),
  );
  const table = Buffer.alloc(256 * 3);
  palette.forEach((color, i) => table.writeUIntBE(color, i * 3, 3));
  const parts = [
    Buffer.from("GIF89a"), u16(width, height), Buffer.from([0xf7, 0, 0]), table,
    Buffer.from([0x21, 0xff, 11]), Buffer.from("NETSCAPE2.0"), Buffer.from([3, 1, 0, 0, 0]),
  ];
  let shown = null;
  for (const frame of frames) {
    const mapped = Uint8Array.from(frame.pixels, (color) => nearest.get(color));
    let [left, top, right, bottom] = shown ? [width, height, -1, -1] : [0, 0, width - 1, height - 1];
    if (shown) {
      for (let i = 0; i < mapped.length; i += 1) {
        if (mapped[i] === shown[i]) continue;
        const x = i % width;
        const y = (i - x) / width;
        left = Math.min(left, x);
        right = Math.max(right, x);
        top = Math.min(top, y);
        bottom = Math.max(bottom, y);
      }
      // Nothing changed: one transparent pixel carries the delay.
      if (right < 0) [left, top, right, bottom] = [0, 0, 0, 0];
    }
    const w = right - left + 1;
    const h = bottom - top + 1;
    const area = new Uint8Array(w * h);
    for (let y = 0; y < h; y += 1) {
      for (let x = 0; x < w; x += 1) {
        const i = (top + y) * width + left + x;
        area[y * w + x] = shown && mapped[i] === shown[i] ? 255 : mapped[i];
      }
    }
    parts.push(
      Buffer.from([0x21, 0xf9, 4, shown ? 5 : 4]), u16(Math.round(frame.ms / 10)), Buffer.from([255, 0]),
      Buffer.from([0x2c]), u16(left, top, w, h), Buffer.from([0, 8]),
    );
    const data = lzw(area);
    for (let at = 0; at < data.length; at += 255) {
      const block = data.subarray(at, at + 255);
      parts.push(Buffer.from([block.length]), block);
    }
    parts.push(Buffer.from([0]));
    shown = mapped;
  }
  parts.push(Buffer.from([0x3b]));
  return Buffer.concat(parts);
}
