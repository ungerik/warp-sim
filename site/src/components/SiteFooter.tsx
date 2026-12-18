import { useBrowserValue } from '../hydration';

/** The copyright note and a link to the author's site, below every page's main column. */
export function SiteFooter() {
  // The reader's current year; the prerendered HTML has the build's, which
  // hydration keeps until the render after.
  const year = useBrowserValue(() => new Date().getFullYear(), __BUILD_YEAR__);
  return (
    <footer className="site-footer">
      © {year} Erik Unger <span aria-hidden="true">·</span>{' '}
      <a href="https://unger.software">unger.software</a>
    </footer>
  );
}
