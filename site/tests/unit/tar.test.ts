// @vitest-environment node
import { execFileSync } from 'node:child_process';
import {
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  statSync,
  symlinkSync,
  utimesSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

import { afterEach, describe, expect, it } from 'vitest';

import { tarGz } from '../../scripts/tar.mjs';

const dirs: string[] = [];
function tempDir(): string {
  const dir = mkdtempSync(join(tmpdir(), 'warp-sim-tar-'));
  dirs.push(dir);
  return dir;
}
afterEach(() => {
  for (const dir of dirs.splice(0)) rmSync(dir, { recursive: true, force: true });
});

// Over ustar's 100-byte name field, as Demo 6's asset paths nearly are.
const LONG = `demo/s4/assets/${'a'.repeat(64)}/${'b'.repeat(64)}.png`;

/** A small site: nested files, an empty directory and a name over 100 bytes. */
function site(root: string, stamp: number): void {
  mkdirSync(join(root, 'assets'), { recursive: true });
  mkdirSync(join(root, 'empty'));
  mkdirSync(join(root, LONG, '..'), { recursive: true });
  const files: Record<string, string | Buffer> = {
    'index.html': '<!doctype html>\n',
    'assets/app.js': 'export {};\n',
    'assets/module.wasm': Buffer.from([0, 0x61, 0x73, 0x6d, 1, 0, 0, 0]),
    'B.json': '{}',
    [LONG]: Buffer.alloc(1300, 7),
  };
  for (const [name, data] of Object.entries(files)) {
    writeFileSync(join(root, name), data);
    utimesSync(join(root, name), stamp, stamp);
  }
}

describe('tarGz', () => {
  // Value: protects=the release tar has the same bytes for the same files wherever and whenever it is packed; fails_when=entry order follows the disk, the files' own times or owners leak in, or gzip stamps its time or OS; why_new=the release is new (static hosting contract); seam=none; no_claim=the build's own reproducibility (scripts/wasm.mjs's path remapping, checked by scripts/release.mjs)
  it('packs the same files to the same bytes, whatever their times on disk', () => {
    const a = tempDir();
    const b = tempDir();
    site(a, 1_000_000);
    site(b, 2_000_000);
    const tar = tarGz(a, 'public', 1_700_000_000);
    expect(tarGz(b, 'public', 1_700_000_000).equals(tar)).toBe(true);
    expect(tarGz(a, 'public', 1_700_000_001).equals(tar)).toBe(false);
    // gzip's header: no time, OS unknown.
    expect([...tar.subarray(4, 8)]).toEqual([0, 0, 0, 0]);
    expect(tar[9]).toBe(255);
  });

  // Value: protects=the server's tar unpacks the release to public/ with every file's bytes, the empty directories, the long asset names and the commit's time; fails_when=a header field or checksum is wrong, a long path is cut, or entries lose their public/ prefix; why_new=the tar writer is new; seam=the system tar (GNU on CI, bsdtar on macOS); no_claim=other archivers
  it('unpacks with the system tar to public/, in byte order of the paths', () => {
    const src = tempDir();
    site(src, 1_000_000);
    const archive = join(tempDir(), 'release.tar.gz');
    writeFileSync(archive, tarGz(src, 'public', 1_700_000_000));

    const listed = execFileSync('tar', ['-tzf', archive], { encoding: 'utf8' }).trim().split('\n');
    expect(listed).toEqual([
      'public/',
      'public/B.json',
      'public/assets/',
      'public/assets/app.js',
      'public/assets/module.wasm',
      'public/demo/',
      'public/demo/s4/',
      'public/demo/s4/assets/',
      `public/demo/s4/assets/${'a'.repeat(64)}/`,
      `public/${LONG}`,
      'public/empty/',
      'public/index.html',
    ]);

    const out = tempDir();
    execFileSync('tar', ['-xzf', archive, '-C', out]);
    for (const name of ['index.html', 'assets/app.js', 'assets/module.wasm', 'B.json', LONG]) {
      expect(readFileSync(join(out, 'public', name)).equals(readFileSync(join(src, name))), name).toBe(true);
      expect(statSync(join(out, 'public', name)).mtimeMs).toBe(1_700_000_000_000);
    }
    expect(statSync(join(out, 'public', 'empty')).isDirectory()).toBe(true);
  });

  // Value: protects=a release never carries a link Caddy would follow out of its directory; fails_when=walk packs or follows symlinks; why_new=the tar writer is new; seam=none; no_claim=none
  it('refuses a symlink', () => {
    const src = tempDir();
    site(src, 1_000_000);
    symlinkSync('/etc/passwd', join(src, 'assets', 'passwd'));
    expect(() => tarGz(src, 'public', 0)).toThrow(/not a file or directory/);
  });

  // Value: protects=a path ustar cannot hold stops the release instead of unpacking under a cut or wrong name; fails_when=splitPath truncates the name or prefix instead of throwing; why_new=the unpack test covers only paths that fit; seam=none; no_claim=none
  it('refuses a file name ustar cannot hold', () => {
    const src = tempDir();
    writeFileSync(join(src, 'x'.repeat(101)), '');
    expect(() => tarGz(src, 'public', 0)).toThrow(/path too long for ustar/);
  });

  // Value: protects=a directory name ustar cannot hold stops the release instead of writing an entry with an empty name; fails_when=splitPath splits at a directory's trailing slash; why_new=the file-name case above never reaches the trailing slash; seam=none; no_claim=none
  it('refuses a directory name ustar cannot hold', () => {
    const src = tempDir();
    mkdirSync(join(src, 'd'.repeat(100)));
    expect(() => tarGz(src, 'public', 0)).toThrow(/path too long for ustar/);
  });

  // Value: protects=the archive's entries always sit under one relative root (public/ on the server); fails_when=the root check accepts an absolute, trailing-slash or empty root; why_new=the other tests pass 'public' only; seam=none; no_claim=none
  it.each(['', '/public', 'public/', 'a//b', '.', '..', 'a/../b', 'a\0b'])('refuses the root %j', (root) => {
    expect(() => tarGz(tempDir(), root, 0)).toThrow(/bad root/);
  });

  // Value: protects=a time that is not a whole number of seconds (git printing a signature check before %ct gives NaN) stops the release instead of writing `00000000NaN` into every header; fails_when=octal() writes whatever toString(8) returns; why_new=the other tests pass 0 or a real time; seam=none; no_claim=release.mjs reading the time (it passes --no-show-signature)
  it.each([Number.NaN, -1, 1.5])('refuses the modification time %d', (mtime) => {
    const src = tempDir();
    writeFileSync(join(src, 'a.txt'), 'a');
    expect(() => tarGz(src, 'public', mtime)).toThrow(/not a whole number/);
  });
});
