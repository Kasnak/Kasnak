// ui-decor (K5): badges on the sewing-order cards ("colour film"): linked copies (source / copy,
// AR-18 … AR-20), branch and redwork units (SQ-09, SQ-10, numbered and coloured per unit) and pinned
// machine functions (SM-03). Each badge has a text name for screen readers and a tooltip. The
// lookups are built once per design revision (one map shared by every card).

import { memo } from 'react';
import { useTranslation } from 'react-i18next';
import { GitBranch, Link2, Pin, Route } from 'lucide-react';
import type { BranchUnit, Design, KObject, Link } from '@kasnak/engine-api';
import { useApp } from '../app/context';
import { badgeColor } from './colors';
import { liveCopies, NIL_ID } from './linkGeometry';

interface DecorIndex {
  links: Map<string, { link: Link; index: number; role: 'source' | 'copy' }>;
  units: Map<string, { unit: BranchUnit; n: number }>;
}

const indexes = new WeakMap<Design, DecorIndex>();

/** Link and unit of every object of `design` (cached per design object). */
export function decorIndex(design: Design | null): DecorIndex | null {
  if (!design) return null;
  let ix = indexes.get(design);
  if (!ix) {
    ix = { links: new Map(), units: new Map() };
    (design.links ?? []).forEach((link, index) => {
      ix!.links.set(link.source, { link, index, role: 'source' });
      for (const c of link.copies) if (c !== NIL_ID) ix!.links.set(c, { link, index, role: 'copy' });
    });
    (design.branches ?? []).forEach((unit, i) => {
      for (const m of unit.members) ix!.units.set(m, { unit, n: i + 1 });
    });
    indexes.set(design, ix);
  }
  return ix;
}

export const FilmBadges = memo(function FilmBadges({ o }: { o: KObject }) {
  const { t } = useTranslation();
  const design = useApp((s) => s.design);
  const ix = decorIndex(design);
  const link = ix?.links.get(o.id);
  const unit = ix?.units.get(o.id);
  const pins = o.pins?.length ?? 0;
  if (!link && !unit && !pins) return null;
  const linkText = link ? (link.role === 'source' ? t('decor.film.source', { count: liveCopies(link.link).length, kind: t(`decor.link.${link.link.kind.type}`) }) : t('decor.film.copy', { kind: t(`decor.link.${link.link.kind.type}`) })) : '';
  const unitText = unit ? t(unit.unit.redwork ? 'decor.film.redwork' : 'decor.film.branch', { n: unit.n }) : '';
  return (
    <span className="k-decor-film">
      {link && (
        <span className={`k-decor-film-badge link ${link.role}`} role="img" aria-label={linkText} title={linkText} style={{ ['--k-decor-badge' as string]: badgeColor(link.index) }}>
          <Link2 size={9} aria-hidden />
        </span>
      )}
      {unit && (
        <span className={`k-decor-film-badge unit${unit.unit.redwork ? ' redwork' : ''}`} role="img" aria-label={unitText} title={unitText} style={{ ['--k-decor-badge' as string]: badgeColor(unit.n - 1) }}>
          {unit.unit.redwork ? <Route size={9} aria-hidden /> : <GitBranch size={9} aria-hidden />}
          {unit.n}
        </span>
      )}
      {pins > 0 && (
        <span className="k-decor-film-badge pins" role="img" aria-label={t('decor.film.pins', { count: pins })} title={t('decor.film.pins', { count: pins })}>
          <Pin size={9} aria-hidden />
          {pins > 1 ? pins : ''}
        </span>
      )}
    </span>
  );
});
