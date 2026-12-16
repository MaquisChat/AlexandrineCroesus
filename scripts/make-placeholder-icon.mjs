// Writes a plain 512 x 512 RGBA PNG (one flat colour). Usage: node make-placeholder-icon.mjs <output.png>
import { writeFileSync } from "node:fs";
import { crc32, deflateSync } from "node:zlib";

const size = 512;
const pixel = Buffer.from([0x1f, 0x3a, 0x5f, 0xff]);
const row = Buffer.concat([Buffer.from([0]), Buffer.alloc(size * 4, pixel)]);
const raw = Buffer.alloc(row.length * size, row);

function chunk(kind, data) {
  const body = Buffer.concat([Buffer.from(kind, "ascii"), data]);
  const head = Buffer.alloc(4);
  head.writeUInt32BE(data.length);
  const tail = Buffer.alloc(4);
  tail.writeUInt32BE(crc32(body));
  return Buffer.concat([head, body, tail]);
}

const header = Buffer.alloc(13);
header.writeUInt32BE(size, 0);
header.writeUInt32BE(size, 4);
header.set([8, 6, 0, 0, 0], 8);
writeFileSync(process.argv[2], Buffer.concat([
  Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
  chunk("IHDR", header),
  chunk("IDAT", deflateSync(raw, { level: 9 })),
  chunk("IEND", Buffer.alloc(0)),
]));
