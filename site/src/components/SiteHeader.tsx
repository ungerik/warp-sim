// The bar at the top of every page: the project's name and the topics, each
// opening a menu of its pages with their stills. The menus are <details>
// elements of one name, so they open one at a time and work before the
// script has loaded, and their links are in the prerendered HTML. On a narrow
// screen the topics fold behind a Menu button, which needs the script; with
// scripts switched off they stand unfolded (page.css).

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

  // A menu closes on Escape, on a press outside it, once the focus has left
  // the bar, and once a link in it was followed.
  useEffect(() => {
    const element = nav.current!;
    const close = () => {
      for (const menu of element.querySelectorAll('details[open]')) menu.removeAttribute('open');
      setUnfolded(false);
    };
    const onPointerDown = (e: PointerEvent) => {
      if (!element.contains(e.target as Node)) close();
    };
    const onFocusOut = (e: FocusEvent) => {
      if (e.relatedTarget && !element.contains(e.relatedTarget as Node)) close();
    };
    const onClick = (e: MouseEvent) => {
      const link = (e.target as Element).closest('a');
      if (!link) return;
      close();
      // A link to the page the reader is on goes to its top or to the part it
      // names, and never loads the page again: that would lose the scene in
      // the editor, the camera and the drawn rays (`?debug=rays`).
      const here = link.origin === location.origin && link.pathname === location.pathname;
      if (!here || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
      e.preventDefault();
      if (link.hash) {
        location.hash = link.hash;
        // Also when the address names that part already.
        document.getElementById(link.hash.slice(1))?.scrollIntoView();
      } else {
        // The address no longer names a part the reader has left.
        if (location.hash) history.pushState(null, '', location.pathname + location.search);
        window.scrollTo(0, 0);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      // The focus need not be in the bar while a menu is open: Safari gives
      // a pressed topic none, and a press beside a menu's links takes it away.
      const focused = document.activeElement;
      const menu = element.contains(focused) ? focused!.closest('details[open]') : element.querySelector('details[open]');
      // The focus goes back to what opened the menu.
      menu?.querySelector('summary')?.focus();
      if (menu) menu.removeAttribute('open');
      else {
        // Folding the topics hides what has the focus: it goes to the button.
        const button = element.querySelector<HTMLElement>('.site-unfold[aria-expanded="true"]');
        button?.focus();
        close();
      }
    };
    document.addEventListener('pointerdown', onPointerDown);
    document.addEventListener('keydown', onKeyDown);
    element.addEventListener('focusout', onFocusOut);
    element.addEventListener('click', onClick);
    return () => {
      document.removeEventListener('pointerdown', onPointerDown);
      document.removeEventListener('keydown', onKeyDown);
      element.removeEventListener('focusout', onFocusOut);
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
