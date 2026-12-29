import { REPOSITORY } from '../siteMap';

/** The copyright note, the author's site and the source code, below every page's main column. */
export function SiteFooter() {
  return (
    <footer className="site-footer">
      © Erik Unger <span aria-hidden="true">·</span> <a href="https://unger.software">unger.software</a>{' '}
      <span aria-hidden="true">·</span> <a href={REPOSITORY}>source code on GitHub</a>
    </footer>
  );
}
