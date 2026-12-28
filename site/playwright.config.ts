// Browser tests of the built site (decision D13). The `no-gpu` project runs
// everywhere, CI included: the poster first, the labelled fallbacks when
// WebGPU is absent or offers no adapter, and lazy activation. The `webgpu`
// project needs a real GPU and runs locally only (decision D7 B):
//
//   npm run build && npx playwright test                    # no-gpu
//   npm run build && WARP_GPU_TESTS=1 npx playwright test   # both (Google Chrome)
//
// WARP_SITE_URL tests a server that is already running instead of
// `vite preview`: scripts/check-release.mjs sets it to a release served by
// Caddy, as the host serves it.

import { defineConfig, devices } from '@playwright/test';

const gpu = process.env.WARP_GPU_TESTS === '1';
// A port of this checkout's own (WARP_SITE_PORT overrides it), so tests in
// parallel worktrees never meet on one port, nor test each other's build.
const port =
  Number(process.env.WARP_SITE_PORT) ||
  4173 + ([...process.cwd()].reduce((h, c) => (h * 31 + c.charCodeAt(0)) >>> 0, 7) % 500);
const external = process.env.WARP_SITE_URL;
if (external) console.log(`Testing ${external} (WARP_SITE_URL), not this checkout's build`);

export default defineConfig({
  testDir: 'tests/e2e',
  timeout: 60_000,
  fullyParallel: false,
  workers: 1,
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? 'github' : 'list',
  webServer: external
    ? undefined
    : {
        command: `npx vite preview --port ${port} --strictPort`,
        port,
        // Never another workspace's server on the same port: always this build.
        reuseExistingServer: false,
      },
  use: { baseURL: external ?? `http://localhost:${port}/` },
  projects: [
    {
      name: 'no-gpu',
      testMatch: /(fallback|spine|prerender)\.spec\.ts/,
      use: { ...devices['Desktop Chrome'] },
    },
    ...(gpu
      ? [
          {
            name: 'webgpu',
            testMatch: /(webgpu|photo-sky|prerender)\.spec\.ts/,
            use: {
              ...devices['Desktop Chrome'],
              deviceScaleFactor: 1,
              channel: 'chrome',
              launchOptions: {
                args: [
                  '--enable-unsafe-webgpu',
                  // A test picture in place of a webcam, granted unasked (photo-sky.spec.ts).
                  '--use-fake-device-for-media-stream',
                  '--use-fake-ui-for-media-stream',
                ],
              },
            },
          },
        ]
      : []),
  ],
});
