// wave Z (D-66): "Connect gaps up to N mm" in the sewing-order strip's header, bound to the design's
// `settings.travel_threshold`. While the slider moves, the canvas shows the pattern with the new
// value (`previewPattern` of a `set_settings` command), the popover the trims before → after, and
// the canvas layer (IssuesCanvas.tsx) marks the gaps that would be sewn instead of trimmed.
// Releasing applies the value as one undo step. A non-modal popover: the canvas stays usable.

import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import * as Popover from '@radix-ui/react-popover';
import { Link2 } from 'lucide-react';
import type { PatternData, Point } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { openWithoutKeyboard } from '../app/device';
import { cmdLabel } from '../app/labels';
import { formatNum } from '../lib/format';
import { CMD_STITCH, CMD_TRIM, decodeBuffer } from '../lib/stitchBuffer';
import { NumberField } from '../components/common/controls';
import { issuesStore } from './issues';

type Gap = { from: Point; to: Point };

/** Every trim of `p`: where it cuts and where the next stitch starts. */
export function trimsOf(p: PatternData | null): Gap[] {
  if (!p) return [];
  const d = decodeBuffer(p.buffer);
  const out: Gap[] = [];
  for (let i = 0; i < d.count; i++) {
    if (d.kind[i] !== CMD_TRIM) continue;
    let j = i + 1;
    while (j < d.count && d.kind[j] !== CMD_STITCH) j++;
    out.push({ from: { x: d.x[i], y: d.y[i] }, to: j < d.count ? { x: d.x[j], y: d.y[j] } : { x: d.x[i], y: d.y[i] } });
  }
  return out;
}

const at = (p: Point) => `${p.x.toFixed(2)},${p.y.toFixed(2)}`;

/** Trims of `before` that `after` no longer has: gaps sewn across instead. */
export function sewnGaps(before: Gap[], after: Gap[]): Gap[] {
  const left = new Set(after.map((g) => at(g.from)));
  return before.filter((g) => !left.has(at(g.from)));
}

export function ConnectGaps() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const value = useApp((s) => s.design?.settings.travel_threshold);
  const pattern = useApp((s) => s.pattern);
  const preview = useApp((s) => s.previewPattern);
  const [live, setLive] = useState<number | null>(null);
  const before = useMemo(() => trimsOf(pattern), [pattern]);
  const after = useMemo(() => (live !== null && preview ? trimsOf(preview) : before), [live, preview, before]);
  const sewn = useMemo(() => (live !== null ? sewnGaps(before, after) : []), [live, before, after]);
  useEffect(() => {
    issuesStore(c).setState({ gaps: sewn.length ? sewn : null });
  }, [c, sewn]);
  useEffect(() => () => issuesStore(c).setState({ gaps: null }), [c]);
  if (value === undefined) return null;
  const end = () => {
    setLive(null);
    c.cancelPreview();
  };
  return (
    <Popover.Root onOpenChange={(open) => !open && live !== null && end()}>
      <Popover.Trigger className="k-btn ghost small" title={t('issues.connect.hint')}>
        <Link2 size={14} aria-hidden /> {t('issues.connect.button', { value: formatNum(value, i18n.language) })}
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content className="k-popover k-connect-popover" side="top" align="end" sideOffset={6} collisionPadding={8} onOpenAutoFocus={openWithoutKeyboard}>
          <h4 className="k-popover-title">{t('issues.connect.title')}</h4>
          <NumberField
            label={t('issues.connect.label')}
            hint={t('issues.connect.hint')}
            value={value}
            min={0}
            max={10}
            hardMax={50}
            step={0.5}
            decimals={1}
            unit={t('units.mm')}
            slider
            onPreview={(v) => {
              setLive(v);
              c.previewBuild((d) => ({ type: 'set_settings', settings: { ...d.settings, travel_threshold: v } }));
            }}
            onCommit={(v) => {
              setLive(null);
              void c.setSettings({ travel_threshold: v }, cmdLabel('issues.connect.cmd'));
            }}
            onCancel={end}
          />
          <p className="k-connect-trims" role="status">
            {t('issues.connect.trims', { before: before.length, after: after.length })}
          </p>
          {sewn.length > 0 && <p className="k-field-hint">{t('issues.connect.sewn', { count: sewn.length })}</p>}
          <p className="k-field-hint">{t('issues.connect.hint')}</p>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
