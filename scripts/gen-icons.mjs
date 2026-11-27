// 生成简单的占位图标（纯色圆角 + 喇叭符号感），用 PNG 原始编码实现，无第三方依赖
import { writeFileSync, mkdirSync } from "node:fs";
import { deflateSync } from "node:zlib";
import { join } from "node:path";

function crc32(buf) {
  let c = ~0;
  for (const b of buf) {
    c ^= b;
    for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (0xedb88320 & -(c & 1));
  }
  return (~c) >>> 0;
}
function chunk(type, data) {
  const len = Buffer.alloc(4); len.writeUInt32BE(data.length);
  const t = Buffer.from(type, "ascii");
  const crc = Buffer.alloc(4); crc.writeUInt32BE(crc32(Buffer.concat([t, data])));
  return Buffer.concat([len, t, data, crc]);
}
function png(size) {
  const raw = Buffer.alloc((size * 4 + 1) * size);
  const cx = size / 2, cy = size / 2, r = size * 0.32;
  let p = 0;
  for (let y = 0; y < size; y++) {
    raw[p++] = 0;
    for (let x = 0; x < size; x++) {
      const dx = x - cx, dy = y - cy;
      const inCircle = dx * dx + dy * dy < r * r;
      const inBox = x > cx - size * 0.05 && x < cx + size * 0.22 && Math.abs(dy) < size * 0.12;
      const bright = inCircle || inBox;
      raw[p++] = bright ? 232 : 30;
      raw[p++] = bright ? 238 : 35;
      raw[p++] = bright ? 250 : 50;
      raw[p++] = 255;
    }
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0); ihdr.writeUInt32BE(size, 4);
  ihdr[8] = 8; ihdr[9] = 6; ihdr[10] = 0; ihdr[11] = 0; ihdr[12] = 0;
  return Buffer.concat([
    Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
    chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(raw, { level: 9 })),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

const dir = join(process.cwd(), "src-tauri", "icons");
mkdirSync(dir, { recursive: true });
const sizes = [["32x32.png", 32], ["128x128.png", 128], ["128x128@2x.png", 256], ["icon.png", 512]];
const blobs = {};
for (const [name, size] of sizes) {
  const buf = png(size);
  blobs[name] = buf;
  writeFileSync(join(dir, name), buf);
  console.log("生成", name);
}

// 生成 ICO（内嵌 PNG，Vista+ 支持）
{
  const entries = [
    { name: "32x32.png", size: 32 },
    { name: "128x128.png", size: 128 },
    { name: "128x128@2x.png", size: 256 },
  ];
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0); header.writeUInt16LE(1, 2); header.writeUInt16LE(entries.length, 4);
  const dirEntries = Buffer.alloc(16 * entries.length);
  let offset = 6 + 16 * entries.length;
  const images = [];
  entries.forEach((e, i) => {
    const b = blobs[e.name];
    dirEntries[i * 16] = e.size >= 256 ? 0 : e.size;
    dirEntries[i * 16 + 1] = e.size >= 256 ? 0 : e.size;
    dirEntries[i * 16 + 2] = 0; dirEntries[i * 16 + 3] = 0;
    dirEntries.writeUInt16LE(1, i * 16 + 4);
    dirEntries.writeUInt16LE(32, i * 16 + 6);
    dirEntries.writeUInt32LE(b.length, i * 16 + 8);
    dirEntries.writeUInt32LE(offset, i * 16 + 12);
    offset += b.length;
    images.push(b);
  });
  writeFileSync(join(dir, "icon.ico"), Buffer.concat([header, dirEntries, ...images]));
  console.log("生成 icon.ico");
}
