// What the site has, in reading order: the one list behind the menu
// (SiteHeader), the home page's cards (main.tsx) and the card that leads on
// at the end of each page (NextPage).

/** Every page of the site (site/*.html without the ending; index.html is home). */
export type SitePageId =
  | 'home'
  | 'voyage'
  | 's4'
  | 'black-hole'
  | 'two-black-holes'
  | 'space-in-motion'
  | 'wormhole'
  | 'hole-to-wormhole'
  | 'how-it-works'
  | 'editor';

export interface SiteEntry {
  /** The page it opens, or the page it is a part of; none for another site. */
  page?: Exclude<SitePageId, 'home'>;
  href: string;
  label: string;
  /** One line that says what the reader gets. */
  line: string;
  /** Its still, `art/<image>.webp` (scripts/art.mjs). */
  image: string;
}

export interface SiteTopic {
  id: string;
  label: string;
  lead: string;
  entries: readonly SiteEntry[];
}

/** The project's source code. */
export const REPOSITORY = 'https://github.com/ungerik/warp-sim';

const VALIDATION = `${REPOSITORY}/blob/main/docs/validation.md`;

export const EDITOR: SiteEntry = {
  page: 'editor',
  href: 'editor.html',
  label: 'Editor',
  line: 'Build your own spacetime from black holes and bubbles, and measure it.',
  image: 'editor',
};

export const TOPICS: readonly SiteTopic[] = [
  {
    id: 'warp-bubbles',
    label: 'Warp bubbles',
    lead: 'Space that carries a ship along with it.',
    entries: [
      {
        page: 'voyage',
        href: 'voyage.html',
        label: 'Past the speed of light',
        line: 'Ride a ship in a warp bubble past light speed, or watch it pass from beside the track.',
        image: 'voyage',
      },
      {
        page: 's4',
        href: 's4.html',
        label: 'The S4 hover test',
        line: 'Bob Lazar’s disc in a warp bubble you can tune, over real desert terrain.',
        image: 's4',
      },
    ],
  },
  {
    id: 'black-holes',
    label: 'Black holes',
    lead: 'Where light itself is turned around.',
    entries: [
      {
        page: 'black-hole',
        href: 'black-hole.html',
        label: 'Fly around a black hole',
        line: 'Go close to the horizon, with stars or your own photo behind it.',
        image: 'black-hole',
      },
      {
        page: 'black-hole',
        href: 'black-hole.html#interstellar',
        label: 'Interstellar’s disk',
        line: 'As the film showed it, and as physics says it looks.',
        image: 'interstellar',
      },
      {
        page: 'black-hole',
        href: 'black-hole.html#telescope',
        label: 'Beside the real image',
        line: 'Our simulation next to the telescope’s M87* and Sagittarius A*.',
        image: 'telescope',
      },
      {
        page: 'two-black-holes',
        href: 'two-black-holes.html',
        label: 'Two black holes at once',
        line: 'Each bends the other’s shadow, again and again.',
        image: 'two-black-holes',
      },
      {
        page: 'space-in-motion',
        href: 'space-in-motion.html',
        label: 'Space in motion',
        line: 'Space flows into a hole, and waves of it travel out from a pair.',
        image: 'space-in-motion',
      },
    ],
  },
  {
    id: 'wormholes',
    label: 'Wormholes',
    lead: 'A ball in the sky with another universe inside.',
    entries: [
      {
        page: 'wormhole',
        href: 'wormhole.html',
        label: 'Through a wormhole',
        line: 'Fly in, and choose what waits on the other side.',
        image: 'wormhole',
      },
      {
        page: 'hole-to-wormhole',
        href: 'hole-to-wormhole.html',
        label: 'From black hole to wormhole',
        line: 'One slider opens a tunnel in the dark.',
        image: 'hole-to-wormhole',
      },
    ],
  },
  {
    id: 'how-it-works',
    label: 'How it works',
    lead: 'How the pictures are made, and how we know they are right.',
    entries: [
      {
        page: 'how-it-works',
        href: 'how-it-works.html',
        label: 'How a picture is traced',
        line: 'Follow the light rays, step by step.',
        image: 'rays',
      },
      {
        page: 'how-it-works',
        href: 'how-it-works.html#formulas',
        label: 'Where the formulas come from',
        line: 'One formula, two programs, and what checks them.',
        image: 'formulas',
      },
      {
        href: VALIDATION,
        label: 'Validation report',
        line: 'Every test image and its error, on GitHub.',
        image: 'validation',
      },
    ],
  },
];

/** The topic a page belongs to; the home page and the editor stand alone. */
export function topicOf(page: SitePageId): SiteTopic | undefined {
  return TOPICS.find((t) => t.entries.some((e) => e.page === page));
}

/** The pages in reading order, each by the entry that opens it at its top. */
export const READING_ORDER: readonly SiteEntry[] = [...TOPICS.flatMap((t) => t.entries), EDITOR].filter(
  (e) => e.page && !e.href.includes('#'),
);
