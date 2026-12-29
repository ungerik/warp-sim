import { Fragment } from 'react';

export type SitePageId = 'home' | 'voyage' | 'black-hole' | 'two-black-holes' | 'lattice' | 'gravitational-wave' | 'wormhole' | 'hole-to-wormhole' | 's4' | 'raytracing' | 'engine' | 'editor';

export interface SiteNavItem {
  id: Exclude<SitePageId, 'home'>;
  href: string;
  label: string;
}

/**
 * Shared top-level navigation across every page of the site, ordered with
 * the interactive demos first, followed by the two technical explainers and
 * the spacetime editor.
 */
export const SITE_NAV_ITEMS: readonly SiteNavItem[] = [
  { id: 'voyage', href: 'voyage.html', label: 'Warp voyage' },
  { id: 'black-hole', href: 'black-hole.html', label: 'Black hole' },
  { id: 'two-black-holes', href: 'two-black-holes.html', label: 'Two black holes' },
  { id: 'lattice', href: 'lattice.html', label: 'Flowing space' },
  { id: 'gravitational-wave', href: 'gravitational-wave.html', label: 'Waves' },
  { id: 'wormhole', href: 'wormhole.html', label: 'Wormhole' },
  { id: 'hole-to-wormhole', href: 'hole-to-wormhole.html', label: 'Hole to wormhole' },
  { id: 's4', href: 's4.html', label: 'S4 hover' },
  { id: 'raytracing', href: 'raytracing.html', label: 'Ray tracing' },
  { id: 'engine', href: 'engine.html', label: 'Engine' },
  { id: 'editor', href: 'editor.html', label: 'Editor' },
];

export function SiteNav({ current }: { current: SitePageId }) {
  return (
    <nav className="product" aria-label="Site">
      {current === 'home' ? (
        <span className="product-current" aria-current="page">
          warp-sim
        </span>
      ) : (
        <a href="./">warp-sim</a>
      )}
      {SITE_NAV_ITEMS.map((item) => (
        <Fragment key={item.id}>
          {' '}
          <span aria-hidden="true">·</span>{' '}
          {current === item.id ? (
            <span className="product-current" aria-current="page">
              {item.label}
            </span>
          ) : (
            <a href={item.href}>{item.label}</a>
          )}
        </Fragment>
      ))}
    </nav>
  );
}
