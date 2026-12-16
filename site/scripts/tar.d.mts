/**
 * The gzipped tar of directory `dir`, its entries under `root/` (no leading
 * or trailing slash), each dated `mtime` (seconds since 1970): the same
 * bytes for the same files on every machine (scripts/tar.mjs).
 */
export function tarGz(dir: string, root: string, mtime: number): Buffer;
