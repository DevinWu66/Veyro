// Veyro icon pipeline: extracts the rounded-square artwork from its black canvas, adds alpha,
// applies a Lanczos3 low-pass resize, and writes PNGs plus a multi-resolution PNG-in-ICO.
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { fileURLToPath } from 'node:url';
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const source = path.join(root, 'docs', 'brand', 'veyro-globe-v-orbit-source.png');
const outDir = path.join(root, 'src-tauri', 'icons');
function decodePng24(buf) {
  if (buf.subarray(0, 8).toString('hex') !== '89504e470d0a1a0a') throw new Error('not PNG');
  let off = 8, W = 0, H = 0, depth = 0, colorType = 0; const idat = [];
  while (off < buf.length) { const len = buf.readUInt32BE(off); const type = buf.subarray(off + 4, off + 8).toString('latin1'); const data = buf.subarray(off + 8, off + 8 + len); if (type === 'IHDR') { W = data.readUInt32BE(0); H = data.readUInt32BE(4); depth = data[8]; colorType = data[9]; } if (type === 'IDAT') idat.push(data); off += 12 + len; }
  if (depth !== 8 || colorType !== 2) throw new Error('expected 8-bit truecolor PNG');
  const raw = zlib.inflateSync(Buffer.concat(idat)); const bpp = 3, stride = W * 3; const rgb = Buffer.alloc(W * H * 3); let rp = 0;
  for (let y = 0; y < H; y++) { const ft = raw[rp++]; const row = raw.subarray(rp, rp + stride); rp += stride; const out = Buffer.alloc(stride); for (let x = 0; x < stride; x++) { const a = x >= bpp ? out[x - bpp] : 0; const b = y > 0 ? rgb[(y - 1) * stride + x] : 0; const c = (x >= bpp && y > 0) ? rgb[(y - 1) * stride + x - bpp] : 0; let v = 0; if (ft === 0) v = row[x]; else if (ft === 1) v = row[x] + a; else if (ft === 2) v = row[x] + b; else if (ft === 3) v = row[x] + Math.floor((a + b) / 2); else if (ft === 4) { const p = a + b - c; const pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c); v = row[x] + (pa <= pb && pa <= pc ? a : pb <= pc ? b : c); } out[x] = v & 255; } out.copy(rgb, y * stride); }
  return { W, H, rgb };
}
const { W, H, rgb } = decodePng24(fs.readFileSync(source));
// Rounded-square silhouette measured from the source artwork (canvas is opaque black).
const rect = { x0: 85.0, x1: 1169.0, y0: 83.0, y1: 1158.0, radius: 220.0 };
const cx = (rect.x0 + rect.x1) / 2, cy = (rect.y0 + rect.y1) / 2, hx = (rect.x1 - rect.x0) / 2, hy = (rect.y1 - rect.y0) / 2, rr = rect.radius;
const master = new Float32Array(W * H * 4);
for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
  const px = x + 0.5, py = y + 0.5; const qx = Math.abs(px - cx) - (hx - rr), qy = Math.abs(py - cy) - (hy - rr); const outside = Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) + Math.min(Math.max(qx, qy), 0) - rr; const alpha = Math.max(0, Math.min(1, 0.5 - outside));
  const si = (y * W + x) * 3, di = (y * W + x) * 4; const r = rgb[si], g = rgb[si + 1], b = rgb[si + 2];
  master[di] = r * alpha; master[di + 1] = g * alpha; master[di + 2] = b * alpha; master[di + 3] = alpha * 255;
}
function sinc(x) { if (x === 0) return 1; const px = Math.PI * x; return Math.sin(px) / px; }
function lanczos(x) { const a = Math.abs(x); return a >= 3 ? 0 : sinc(x) * sinc(x / 3); }
const cropX = 75.0, cropY = 68.5, cropSide = 1104.0;
function resize(n) {
  const factor = cropSide / n; const radius = 3 * factor;
  const horiz = []; for (let ox = 0; ox < n; ox++) { const sx = cropX + (ox + 0.5) * factor - 0.5; const lo = Math.ceil(sx - radius), hi = Math.floor(sx + radius); const taps = []; let sum = 0; for (let i = lo; i <= hi; i++) { const w = lanczos((i - sx) / factor); if (w !== 0) { taps.push([i, w]); sum += w; } } for (const t of taps) t[1] /= sum; horiz.push(taps); }
  const inter = new Float32Array(H * n * 4);
  for (let y = 0; y < H; y++) { const rowBase = y * W * 4; for (let ox = 0; ox < n; ox++) { let r = 0, g = 0, b = 0, a = 0; const taps = horiz[ox]; for (let t = 0; t < taps.length; t++) { const i = taps[t][0]; if (i < 0 || i >= W) continue; const w = taps[t][1]; const si = rowBase + i * 4; r += master[si] * w; g += master[si + 1] * w; b += master[si + 2] * w; a += master[si + 3] * w; } const di = (y * n + ox) * 4; inter[di] = r; inter[di + 1] = g; inter[di + 2] = b; inter[di + 3] = a; } }
  const out = Buffer.alloc(n * n * 4); const vert = []; for (let oy = 0; oy < n; oy++) { const sy = cropY + (oy + 0.5) * factor - 0.5; const lo = Math.ceil(sy - radius), hi = Math.floor(sy + radius); const taps = []; let sum = 0; for (let j = lo; j <= hi; j++) { const w = lanczos((j - sy) / factor); if (w !== 0) { taps.push([j, w]); sum += w; } } for (const t of taps) t[1] /= sum; vert.push(taps); }
  for (let oy = 0; oy < n; oy++) { for (let x = 0; x < n; x++) { let r = 0, g = 0, b = 0, a = 0; const taps = vert[oy]; for (let t = 0; t < taps.length; t++) { const j = taps[t][0]; if (j < 0 || j >= H) continue; const w = taps[t][1]; const si = (j * n + x) * 4; r += inter[si] * w; g += inter[si + 1] * w; b += inter[si + 2] * w; a += inter[si + 3] * w; } const di = (oy * n + x) * 4; const alpha = Math.max(0, Math.min(255, Math.round(a))); out[di + 3] = alpha; if (alpha > 0) { out[di] = Math.max(0, Math.min(255, Math.round(r * 255 / a))); out[di + 1] = Math.max(0, Math.min(255, Math.round(g * 255 / a))); out[di + 2] = Math.max(0, Math.min(255, Math.round(b * 255 / a))); } } }
  return out;
}
const crcTable = new Uint32Array(256); for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = (c & 1) ? (0xedb88320 ^ (c >>> 1)) : (c >>> 1); crcTable[n] = c >>> 0; }
function crc32(buf) { let c = 0xffffffff; for (let i = 0; i < buf.length; i++) c = crcTable[(c ^ buf[i]) & 255] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; }
function chunk(type, data) { const len = Buffer.alloc(4); len.writeUInt32BE(data.length); const td = Buffer.concat([Buffer.from(type, 'latin1'), data]); const crc = Buffer.alloc(4); crc.writeUInt32BE(crc32(td)); return Buffer.concat([len, td, crc]); }
function encodePng(n, data) { const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(n, 0); ihdr.writeUInt32BE(n, 4); ihdr[8] = 8; ihdr[9] = 6; const raw = Buffer.alloc((n * 4 + 1) * n); for (let y = 0; y < n; y++) { raw[y * (n * 4 + 1)] = 0; data.copy(raw, y * (n * 4 + 1) + 1, y * n * 4, (y + 1) * n * 4); } return Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]), chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw, { level: 9 })), chunk('IEND', Buffer.alloc(0))]); }
const sizes = [16, 24, 32, 48, 64, 128, 256, 512];
const rendered = {}; for (const s of sizes) { rendered[s] = encodePng(s, resize(s)); }
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, '32x32.png'), rendered[32]); fs.writeFileSync(path.join(outDir, '128x128.png'), rendered[128]); fs.writeFileSync(path.join(outDir, '128x128@2x.png'), rendered[256]); fs.writeFileSync(path.join(outDir, 'icon.png'), rendered[256]); fs.writeFileSync(path.join(outDir, 'icon-512.png'), rendered[512]);
fs.writeFileSync(path.join(root, 'docs', 'brand', 'veyro-globe-v-orbit-transparent-512.png'), rendered[512]);
const uiDir = path.join(root, 'ui'); fs.writeFileSync(path.join(uiDir, 'brand-icon.png'), rendered[128]);
const icoSizes = [16, 24, 32, 48, 64, 128, 256]; const header = Buffer.alloc(6); header.writeUInt16LE(0, 0); header.writeUInt16LE(1, 2); header.writeUInt16LE(icoSizes.length, 4); const entries = []; let offset = 6 + 16 * icoSizes.length; for (const s of icoSizes) { const png = rendered[s]; const e = Buffer.alloc(16); e[0] = s === 256 ? 0 : s; e[1] = s === 256 ? 0 : s; e.writeUInt16LE(1, 4); e.writeUInt16LE(32, 6); e.writeUInt32LE(png.length, 8); e.writeUInt32LE(offset, 12); entries.push(e); offset += png.length; } fs.writeFileSync(path.join(outDir, 'icon.ico'), Buffer.concat([header, ...entries, ...icoSizes.map(s => rendered[s])]));
fs.mkdirSync(path.join(root, 'dist', 'Veyro'), { recursive: true }); fs.copyFileSync(path.join(outDir, 'icon.ico'), path.join(root, 'dist', 'Veyro', 'Veyro.ico'));
console.log('Generated icon assets:', sizes.join(', '), '| ICO bytes:', fs.statSync(path.join(outDir, 'icon.ico')).size);