// The frame every page shares: the bar with the topics, the page itself (a
// white sheet over the night sky where the window is wide, page.css), the
// card that leads on to the next page, and the copyright note.

import type { ReactNode } from 'react';

import { READING_ORDER, type SitePageId, topicOf } from '../siteMap';
import { SiteFooter } from './SiteFooter';
import { SiteHeader } from './SiteHeader';

/** The page after this one in reading order; the editor, a tool, ends it. */
function NextPage({ page }: { page: SitePageId }) {
  const next = READING_ORDER[READING_ORDER.findIndex((e) => e.page === page) + 1];
  if (page === 'home' || !next) return null;
  const topic = topicOf(next.page!);
  return (
    <nav className="next-page" aria-label="Next page">
      <a href={next.href}>
        <img src={`art/${next.image}.webp`} alt="" width={960} height={540} loading="lazy" />
        <span>
          <small>{topic && topic !== topicOf(page) ? `Next: ${topic.label}` : 'Next'}</small>
          <strong>{next.label}</strong>
          <span>{next.line}</span>
        </span>
      </a>
    </nav>
  );
}

interface SitePageProps {
  page: SitePageId;
  className?: string;
  /** Spans the window above the sheet (the home page's headline over the black hole). */
  lead?: ReactNode;
  children: ReactNode;
}

export function SitePage({ page, className, lead, children }: SitePageProps) {
  const classes = className ? `sheet ${className}` : 'sheet';
  const sheet = (
    <>
      {children}
      <NextPage page={page} />
      <SiteFooter />
    </>
  );
  return (
    <>
      <SiteHeader current={page} />
      {lead ? (
        <main>
          {lead}
          <div className={classes}>{sheet}</div>
        </main>
      ) : (
        <main className={classes}>{sheet}</main>
      )}
    </>
  );
}
