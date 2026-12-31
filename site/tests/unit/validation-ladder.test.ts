// @vitest-environment node
// The validation-ladder figure on black-hole.html quotes numbers from the
// committed validation evidence (docs/validation/data.json) and uses the
// generated images in docs/validation/images/. Keep them in sync.
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

const repo = join(dirname(fileURLToPath(import.meta.url)), '..', '..', '..');

interface Band {
  pixels: number;
  sky: number;
  displacement_max_px: number;
  displacement_p99_px: number;
  displacement_median_px: number;
  colour_differences: number;
}

interface ValidationScene {
  name: string;
  geometry: { width: number; height: number };
  comparison: {
    pixels: number;
    judged: Band;
    critical: Band;
    flips: { judged: number; edge_moved: number };
    failed: number;
  };
}

const data = JSON.parse(readFileSync(join(repo, 'docs/validation/data.json'), 'utf8')) as {
  scenes: ValidationScene[];
};
const page = readFileSync(join(repo, 'site/src/black-hole.tsx'), 'utf8');

describe('validation-ladder figure on black-hole.html', () => {
  // Value: protects=the validation-ladder figure on black-hole.html references the generated validation images and quotes numbers that match docs/validation/data.json; fails_when=a referenced image is missing or black-hole.tsx drifts from the committed validation numbers; why_new=the triptych was added to black-hole.tsx (rest of T10); seam=the committed files; no_claim=the visual layout (fallback.spec.ts)
  it('uses the generated validation images and matches data.json', () => {
    for (const file of [
      'black-hole-oracle.png',
      'black-hole-gpu.png',
      'black-hole-heatmap.png',
      'heatmap-legend.svg',
    ]) {
      expect(existsSync(join(repo, 'docs/validation/images', file)), file).toBe(true);
      expect(page).toContain(`images/${file}`);
    }
    const bh = data.scenes.find((s) => s.name === 'black-hole');
    expect(bh).toBeDefined();
    const { judged, critical, flips, failed, pixels } = bh!.comparison;
    expect(page).toContain(`${bh!.geometry.width} × ${bh!.geometry.height}`);
    expect(page).toContain(judged.pixels.toLocaleString('en-US'));
    expect(page).toContain(judged.displacement_max_px.toFixed(4));
    expect(page).toContain(judged.displacement_p99_px.toFixed(4));
    expect(page).toContain(critical.pixels.toLocaleString('en-US'));
    expect(page).toContain(`${((100 * critical.pixels) / pixels).toFixed(2)} %`);
    expect(page).toContain(critical.displacement_max_px.toFixed(4));
    expect(page).toContain(critical.displacement_median_px.toFixed(4));
    expect(judged.colour_differences + critical.colour_differences).toBe(0);
    expect(flips.judged + flips.edge_moved).toBe(0);
    expect(failed).toBe(0);
  });
});
