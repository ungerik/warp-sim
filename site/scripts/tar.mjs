// A gzipped tar of one directory whose bytes depend on the files' paths and
// contents and on `mtime` alone: entries in byte order of their paths,
// directories 0755 and files 0644, owner and group 0 with no names, every
// entry dated `mtime`, and a gzip header with no time and a fixed OS byte.
// The system tars differ in all of these (GNU tar's --sort and --mtime are
// missing from macOS's bsdtar), so the release (scripts/release.mjs) writes
// its archive with this instead. POSIX ustar: GNU tar, bsdtar and Python's
// tarfile read it.

import { lstatSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { gzipSync } from 'node:zlib';

const BLOCK = 512;
/** tar's default record: archives are padded to a whole one. */
const RECORD = 20 * BLOCK;

/** Writes `value` as a NUL-terminated octal number filling `width` bytes. */
function octal(header, offset, width, value) {
  if (!Number.isSafeInteger(value) || value < 0) throw new Error(`tar: ${value} is not a whole number >= 0`);
  const digits = value.toString(8).padStart(width - 1, '0');
  if (digits.length > width - 1) throw new Error(`tar: ${value} does not fit ${width} bytes`);
  header.write(`${digits}\0`, offset, 'ascii');
}

/**
 * Splits `path` into ustar's name (100 bytes) and prefix (155 bytes) at a
 * slash, or throws if no split fits.
 */
function splitPath(path) {
  if (Buffer.byteLength(path) <= 100) return { name: path, prefix: '' };
  for (let i = path.indexOf('/'); i !== -1; i = path.indexOf('/', i + 1)) {
    const prefix = path.slice(0, i);
    const name = path.slice(i + 1);
    if (name !== '' && Buffer.byteLength(prefix) <= 155 && Buffer.byteLength(name) <= 100) return { name, prefix };
  }
  throw new Error(`tar: path too long for ustar: ${path}`);
}

/** The 512-byte ustar header of one entry. */
function header(path, { dir, size, mtime }) {
  const h = Buffer.alloc(BLOCK);
  const { name, prefix } = splitPath(path);
  h.write(name, 0, 'utf8');
  octal(h, 100, 8, dir ? 0o755 : 0o644);
  octal(h, 108, 8, 0); // uid
  octal(h, 116, 8, 0); // gid
  octal(h, 124, 12, size);
  octal(h, 136, 12, mtime);
  h.fill(' ', 148, 156); // the checksum counts its own field as spaces
  h.write(dir ? '5' : '0', 156, 'ascii');
  h.write('ustar\x0000', 257, 'ascii');
  octal(h, 329, 8, 0); // devmajor
  octal(h, 337, 8, 0); // devminor
  h.write(prefix, 345, 'utf8');
  let sum = 0;
  for (const byte of h) sum += byte;
  h.write(`${sum.toString(8).padStart(6, '0')}\0 `, 148, 'ascii');
  return h;
}

/**
 * The entries below `dir` as archive paths under `root`: directories with a
 * trailing slash, in byte order of their paths. Anything but a directory or
 * a regular file (a symlink, say) is refused: Caddy would follow a link out
 * of the release.
 */
function walk(dir, root) {
  const entries = [{ path: `${root}/`, file: dir, dir: true }];
  const names = readdirSync(dir).sort((a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b)));
  for (const name of names) {
    const file = join(dir, name);
    const path = `${root}/${name}`;
    const stat = lstatSync(file);
    if (stat.isDirectory()) entries.push(...walk(file, path));
    else if (stat.isFile()) entries.push({ path, file, dir: false });
    else throw new Error(`tar: not a file or directory: ${file}`);
  }
  return entries;
}

/**
 * The gzipped tar of directory `dir`, its entries under `root/` (no leading
 * or trailing slash), each dated `mtime` (seconds since 1970).
 */
export function tarGz(dir, root, mtime) {
  const segments = root.split('/');
  if (segments.some((s) => s === '' || s === '.' || s === '..' || /[\0-\x1f]/.test(s))) {
    throw new Error(`tar: bad root ${JSON.stringify(root)}`);
  }
  const parts = [];
  for (const entry of walk(dir, root)) {
    const data = entry.dir ? Buffer.alloc(0) : readFileSync(entry.file);
    parts.push(header(entry.path, { dir: entry.dir, size: data.length, mtime }));
    if (data.length) {
      parts.push(data, Buffer.alloc((BLOCK - (data.length % BLOCK)) % BLOCK));
    }
  }
  parts.push(Buffer.alloc(2 * BLOCK)); // the end-of-archive marker
  let tar = Buffer.concat(parts);
  if (tar.length % RECORD) tar = Buffer.concat([tar, Buffer.alloc(RECORD - (tar.length % RECORD))]);
  const gz = gzipSync(tar, { level: 9 });
  // zlib writes the OS it was built for into byte 9 (3 on Linux, 19 on
  // macOS): 255, "unknown", makes the bytes the same on every machine.
  gz[9] = 255;
  return gz;
}
