// The frame every diagnostics figure shares: a white card whose header
// names the figure, its formula and a badge for where its numbers come from
// (diagnostics.css has the look).

import type { ReactNode } from 'react';

/** A card's header: the title and its formula on the left, the badge on the right. */
export function DiagHeader({
  title,
  formula,
  badge,
  badgeKind = 'gr',
}: {
  title: ReactNode;
  /** Shown after the title, ` · ` between them. */
  formula?: ReactNode;
  badge: ReactNode;
  /** `gr` for a GR computation, `info` for an informational reading. */
  badgeKind?: 'gr' | 'info';
}) {
  return (
    <div className="diag-header">
      <div>
        <strong>{title}</strong>
        {formula != null && <span className="diag-formula"> · {formula}</span>}
      </div>
      <span className={`diag-badge diag-badge-${badgeKind}`}>{badge}</span>
    </div>
  );
}

/** A diagnostics card: the header, then the figure and its readings. */
export function DiagCard({
  children,
  ...header
}: {
  title: ReactNode;
  formula?: ReactNode;
  badge: ReactNode;
  badgeKind?: 'gr' | 'info';
  children: ReactNode;
}) {
  return (
    <div className="diag-card">
      <DiagHeader {...header} />
      {children}
    </div>
  );
}
