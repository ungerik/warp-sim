// The bar at the top of every page: the project's name and the topics, each
// opening a menu of its pages with their stills. The menus are <details>
// elements of one name, so they open one at a time and work before the
// script has loaded, and their links are in the prerendered HTML. On a narrow
// screen the topics fold behind a Menu button.

import { useEffect, useRef, useState } from 'react';

import { EDITOR, type SiteEntry, type SitePageId, TOPICS, topicOf } from '../siteMap';

function MenuLink({ entry, current }: { entry: SiteEntry; current: SitePageId }) {
  // A part of the page (`#…`) is a place on it, not the page itself.
  const here = entry.page === current && !entry.href.includes('#');
  return (
    <a href={entry.href} aria-current={here ? 'page' : undefined}>
      {/* Lazy: a closed menu loads no stills. */}
      <img src={`art/${entry.image}.webp`} alt="" width={960} height={540} loading="lazy" />
      <span>
        <strong>{entry.label}</strong>
        <small>{entry.line}</small>
      </span>
    </a>
  );
}

export function SiteHeader({ current }: { current: SitePageId }) {
  const nav = useRef<HTMLElement>(null);
  const [unfolded, setUnfolded] = useState(false);
  const topic = topicOf(current);

  // A menu closes on Escape, on a press outside it, and once a link in it
  // was followed (one to a part of this page leaves the page standing).
  useEffect(() => {
    const element = nav.current!;
    const close = () => {
      for (const menu of element.querySelectorAll('details[open]')) menu.removeAttribute('open');
      setUnfolded(false);
    };
    const onPointerDown = (e: PointerEvent) => {
      if (!element.contains(e.target as Node)) close();
    };
    const onClick = (e: MouseEvent) => {
      if ((e.target as Element).closest('a')) close();
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || !element.contains(document.activeElement)) return;
      const menu = document.activeElement!.closest('details[open]');
      // From inside a menu the focus goes back to what opened it.
      menu?.querySelector('summary')?.focus();
      if (menu) menu.removeAttribute('open');
      else close();
    };
    document.addEventListener('pointerdown', onPointerDown);
    document.addEventListener('keydown', onKeyDown);
    element.addEventListener('click', onClick);
    return () => {
      document.removeEventListener('pointerdown', onPointerDown);
      document.removeEventListener('keydown', onKeyDown);
      element.removeEventListener('click', onClick);
    };
  }, []);

  return (
    <header className="site-header">
      <nav ref={nav} aria-label="Site" data-unfolded={unfolded || undefined}>
        <a className="site-name" href="./" aria-current={current === 'home' ? 'page' : undefined}>
          warp-sim
        </a>
        <button
          type="button"
          className="site-unfold"
          aria-expanded={unfolded}
          aria-controls="site-topics"
          onClick={() => setUnfolded(!unfolded)}
        >
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <path d="M1 3h14M1 8h14M1 13h14" />
          </svg>
          Menu
        </button>
        <ul id="site-topics" className="site-topics">
          {TOPICS.map((t) => (
            <li key={t.id}>
              <details name="site-menu">
                <summary data-current={t === topic || undefined}>{t.label}</summary>
                <div className="site-menu">
                  {t.entries.map((e) => (
                    <MenuLink key={e.href} entry={e} current={current} />
                  ))}
                </div>
              </details>
            </li>
          ))}
          <li>
            <a
              className="site-topic-link"
              href={EDITOR.href}
              aria-current={current === 'editor' ? 'page' : undefined}
              data-current={current === 'editor' || undefined}
            >
              {EDITOR.label}
            </a>
          </li>
        </ul>
      </nav>
    </header>
  );
}
