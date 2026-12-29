/// <reference types="vitest/config" />
import { createReadStream, statSync } from 'node:fs';
import { cp } from 'node:fs/promises';
import { extname, join, normalize, sep } from 'node:path';
import { pipeline } from 'node:stream';
import { fileURLToPath } from 'node:url';

import react from '@vitejs/plugin-react';
import { type Connect, defineConfig, type Plugin } from 'vite';

const TYPES: Record<string, string> = {
  '.html': 'text/html; charset=utf-8',
  '.ico': 'image/x-icon',
  '.jpg': 'image/jpeg',
  '.js': 'text/javascript; charset=utf-8',
  '.json': 'application/json',
  '.png': 'image/png',
  '.txt': 'text/plain; charset=utf-8',
  '.webp': 'image/webp',
  '.xml': 'application/xml',
};

/**
 * Serves `dir` beside the public directory (vite has one) in the dev and
 * preview servers, and copies it into the build: the site's own files (the
 * icons, robots.txt, sitemap.xml, llms.txt and the pages that lead old
 * addresses to new ones at the root), the menu's and the cards' stills at
 * /art/..., the showcase's scenes and their GPU-column posters at /demo/....
 */
function secondPublicDir(dir: string): Plugin {
  /** The file a request names under `dir` and its type, if it is one this serves. */
  const fileOf = (url: string): { file: string; type: string } | undefined => {
    try {
      const file = normalize(join(dir, decodeURIComponent(url.split('?')[0])));
      const type = TYPES[extname(file)];
      const ok = type && file.startsWith(dir + sep) && statSync(file, { throwIfNoEntry: false })?.isFile();
      return ok ? { file, type } : undefined;
    } catch {
      // A malformed escape or a NUL byte names no file of ours.
      return undefined;
    }
  };
  const serve: Connect.NextHandleFunction = (req, res, next) => {
    const found = fileOf(req.url ?? '');
    if (!found) {
      next();
      return;
    }
    const { file, type } = found;
    res.setHeader('Content-Type', type);
    // A read that fails, or a client that goes away, ends both streams
    // (the client sees the connection close) without taking the server
    // down: pipeline destroys the response on an error, so there is no
    // status left to send.
    pipeline(createReadStream(file), res, () => {});
  };
  return {
    name: 'warp-sim-second-public-dir',
    configureServer: (server) => void server.middlewares.use(serve),
    configurePreviewServer: (server) => void server.middlewares.use(serve),
    async writeBundle(options) {
      if (options.dir) await cp(dir, options.dir, { recursive: true });
    },
  };
}

// The scene files and the oracle posters the pages show are the evidence
// page's own (docs/validation): one copy, checked against the code by CI
// (decision D18), served at /scenes/... and /images/.... The showcase's
// scenes and their GPU-column posters are the site's (public/demo).
export default defineConfig({
  base: './',
  plugins: [react(), secondPublicDir(fileURLToPath(new URL('./public', import.meta.url)))],
  publicDir: '../docs/validation',
  // Landing page, interactive demos, the explainer, and the editor.
  build: {
    rollupOptions: {
      input: {
        index: fileURLToPath(new URL('./index.html', import.meta.url)),
        blackHole: fileURLToPath(new URL('./black-hole.html', import.meta.url)),
        twoBlackHoles: fileURLToPath(new URL('./two-black-holes.html', import.meta.url)),
        spaceInMotion: fileURLToPath(new URL('./space-in-motion.html', import.meta.url)),
        wormhole: fileURLToPath(new URL('./wormhole.html', import.meta.url)),
        holeToWormhole: fileURLToPath(new URL('./hole-to-wormhole.html', import.meta.url)),
        s4: fileURLToPath(new URL('./s4.html', import.meta.url)),
        voyage: fileURLToPath(new URL('./voyage.html', import.meta.url)),
        editor: fileURLToPath(new URL('./editor.html', import.meta.url)),
        howItWorks: fileURLToPath(new URL('./how-it-works.html', import.meta.url)),
      },
    },
  },
  test: {
    environment: 'jsdom',
    include: ['tests/unit/**/*.test.{ts,tsx}'],
    setupFiles: ['tests/unit/setup.ts'],
  },
});
