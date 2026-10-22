/// <reference types="vitest/config" />
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

// The scene files and the oracle posters the pages show are the evidence
// page's own (docs/validation): one copy, checked against the code by CI
// (decision D18), served at /scenes/... and /images/....
export default defineConfig({
  base: './',
  plugins: [react()],
  publicDir: '../docs/validation',
  test: {
    environment: 'jsdom',
    include: ['tests/unit/**/*.test.{ts,tsx}'],
    setupFiles: ['tests/unit/setup.ts'],
  },
});
