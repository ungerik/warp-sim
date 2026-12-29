import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { readdirSync } from 'node:fs';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { SitePage } from '../../src/components/SitePage';
import { READING_ORDER, type SitePageId, TOPICS, topicOf } from '../../src/siteMap';

afterEach(cleanup);

const PAGES = ['home', ...READING_ORDER.map((e) => e.page!)] as SitePageId[];
const menus = () => [...document.querySelectorAll('.site-header details')] as HTMLDetailsElement[];

describe('the site map', () => {
  // Value: protects=a page added to the site is reachable from the menu, the home page and the "next" cards; fails_when=a site/*.html is made without an entry in siteMap.ts; why_new=siteMap.ts is new; seam=none; no_claim=where in the order it stands
  it('has every page once', () => {
    const files = readdirSync('.').filter((f) => f.endsWith('.html') && f !== 'index.html');
    expect(READING_ORDER.map((e) => e.href).sort()).toEqual(files.sort());
  });
});

describe('SiteHeader', () => {
  it.each(PAGES)('marks where %s is', (page) => {
    render(
      <SitePage page={page}>
        <h1>Page</h1>
      </SitePage>,
    );
    const nav = screen.getByRole('navigation', { name: 'Site' });
    const current = [...nav.querySelectorAll('[aria-current="page"]')];
    expect(current).toHaveLength(1);
    const marked = [...nav.querySelectorAll('[data-current]')].map((e) => e.textContent);
    expect(marked).toEqual(page === 'home' ? [] : [topicOf(page)?.label ?? 'Editor']);
  });

  // Value: protects=an open menu gets out of the way: on Escape (the focus back on its topic), on a press elsewhere, and after a link to a part of the same page; fails_when=a listener is lost or reads the wrong element; why_new=the menu is new; seam=jsdom's <details>; no_claim=that only one is open at a time (the browser's, by their shared name)
  it('closes its menu on Escape, on a press outside and on a followed link', () => {
    render(
      <SitePage page="black-hole">
        <h1>Page</h1>
      </SitePage>,
    );
    const holes = menus()[1];
    const summary = holes.querySelector('summary')!;
    const link = within(holes).getByRole('link', { name: /Interstellar/, hidden: true });
    link.addEventListener('click', (e) => e.preventDefault());

    holes.open = true;
    link.focus();
    fireEvent.keyDown(link, { key: 'Escape' });
    expect(holes.open).toBe(false);
    expect(document.activeElement).toBe(summary);

    // Also when nothing in the bar has the focus.
    holes.open = true;
    summary.blur();
    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect(holes.open).toBe(false);
    expect(document.activeElement).toBe(summary);

    holes.open = true;
    fireEvent.pointerDown(link);
    expect(holes.open).toBe(true);
    fireEvent.pointerDown(screen.getByRole('heading', { level: 1 }));
    expect(holes.open).toBe(false);

    holes.open = true;
    fireEvent.click(link);
    expect(holes.open).toBe(false);
  });

  // Value: protects=the scene in the editor and the drawn rays on a demo page survive a press on the bar's link to the page itself; fails_when=the link loads the page again, or a part's link drops ?debug=rays; why_new=review found "Editor" in the editor threw the scene away; seam=jsdom's location and a replaced scrollTo; no_claim=links opened in a new tab
  it('never loads the page again that the reader is on', () => {
    const scrollTo = vi.spyOn(window, 'scrollTo').mockImplementation(() => {});
    const pressed = (link: HTMLElement) => !fireEvent.click(link);
    history.replaceState(null, '', '/editor.html?preset=kerr');
    render(
      <SitePage page="editor">
        <h1>Page</h1>
      </SitePage>,
    );
    expect(pressed(screen.getByRole('link', { name: 'Editor' }))).toBe(true);
    expect(scrollTo).toHaveBeenCalledWith(0, 0);
    expect(location.search).toBe('?preset=kerr');
    cleanup();

    history.replaceState(null, '', '/black-hole.html?debug=rays');
    render(
      <SitePage page="black-hole">
        <h1>Page</h1>
      </SitePage>,
    );
    expect(pressed(within(menus()[1]).getByRole('link', { name: /Interstellar/, hidden: true }))).toBe(true);
    expect(location.search + location.hash).toBe('?debug=rays#interstellar');
    // Back to the page's top: the address names no part of it any more.
    expect(pressed(within(menus()[1]).getByRole('link', { name: /Fly around/, hidden: true }))).toBe(true);
    expect(location.search + location.hash).toBe('?debug=rays');
    scrollTo.mockRestore();
    history.replaceState(null, '', '/');
  });

  it('closes its menu when the focus leaves the bar', () => {
    render(
      <SitePage page="voyage">
        <button type="button">Outside</button>
      </SitePage>,
    );
    const [bubbles, holes] = menus();
    bubbles.open = true;
    bubbles.querySelector('summary')!.focus();
    holes.querySelector('summary')!.focus();
    expect(bubbles.open).toBe(true);
    screen.getByRole('button', { name: 'Outside' }).focus();
    expect(bubbles.open).toBe(false);
  });

  it('unfolds and folds the topics on a narrow screen', () => {
    render(
      <SitePage page="home">
        <h1>Page</h1>
      </SitePage>,
    );
    const button = screen.getByRole('button', { name: 'Menu' });
    expect(button.getAttribute('aria-expanded')).toBe('false');
    fireEvent.click(button);
    expect(button.getAttribute('aria-expanded')).toBe('true');
    // Escape on a topic folds them all: the focus must not go with them.
    const topic = document.querySelector('.site-header summary') as HTMLElement;
    topic.focus();
    fireEvent.keyDown(topic, { key: 'Escape' });
    expect(button.getAttribute('aria-expanded')).toBe('false');
    expect(document.activeElement).toBe(button);
  });
});

describe('the card at the end of a page', () => {
  it('leads through every page in order and ends at the editor', () => {
    for (const [i, entry] of READING_ORDER.entries()) {
      render(
        <SitePage page={entry.page!}>
          <h1>Page</h1>
        </SitePage>,
      );
      const next = screen.queryByRole('navigation', { name: 'Next page' });
      expect(next?.querySelector('a')?.getAttribute('href')).toBe(READING_ORDER[i + 1]?.href);
      cleanup();
    }
    expect(READING_ORDER.at(-1)!.page).toBe('editor');
    expect(TOPICS.map((t) => t.label)).toEqual(['Warp bubbles', 'Black holes', 'Wormholes', 'How it works']);
  });
});
