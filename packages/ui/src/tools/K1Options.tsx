// Tool options chip parts of the K1 canvas tools: the snapping toggles (CV-06), the corner radius
// of new rectangles (IN-02), single / triple manual stitches (IN-12) and the knife overlap (AR-15).

import { useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import * as Popover from '@radix-ui/react-popover';
import { Magnet } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { openWithoutKeyboard } from '../app/device';
import { NumberInput } from '../components/common/NumberInput';
import { Segmented, Switch } from '../components/common/controls';
import type { ToolId } from '../store/store';
import { loadSnapPrefs, setSnapPrefs, type SnapPrefs } from './snap';

/** Tools whose points / drags snap. */
export const SNAP_TOOLS: ReadonlySet<ToolId> = new Set<ToolId>([
  'select',
  'nodes',
  'rect',
  'ellipse',
  'polygon',
  'star',
  'line',
  'pen',
  'satin',
  'measure',
  'closedShape',
  'openShape',
  'column',
  'manual',
  'ring',
  'knife',
  'mirror',
]);

export function SnapChip() {
  const { t } = useTranslation();
  const c = useController();
  const prefs = useApp((s) => s.snapPrefs);
  useEffect(() => loadSnapPrefs(c), [c]);
  const row = (key: Exclude<keyof SnapPrefs, 'enabled'>, label: string) => (
    <label className="k-inline-field k-snap-row">
      <Switch checked={prefs[key]} label={label} disabled={!prefs.enabled} onChange={(v) => setSnapPrefs(c, { [key]: v })} />
      {label}
    </label>
  );
  return (
    <span className="k-inline-field">
      <Popover.Root>
        <Popover.Trigger
          className={`k-btn small k-snap-btn${prefs.enabled ? ' on' : ''}`}
          aria-label={t('canvasK1.snapping')}
          title={`${t('canvasK1.snapping')} · ${t('canvasK1.snapAltHint')}`}
        >
          <Magnet size={14} aria-hidden />
          {t('canvasK1.snap')}
        </Popover.Trigger>
        <Popover.Portal>
          <Popover.Content className="k-popover k-snap-popover" side="top" sideOffset={8} collisionPadding={8} onOpenAutoFocus={openWithoutKeyboard}>
            <label className="k-inline-field k-snap-row">
              <Switch checked={prefs.enabled} label={t('canvasK1.snapping')} onChange={(v) => setSnapPrefs(c, { enabled: v })} />
              <strong>{t('canvasK1.snapping')}</strong>
            </label>
            {row('points', t('canvasK1.snapPoints'))}
            {row('bounds', t('canvasK1.snapBounds'))}
            {row('guides', t('canvasK1.snapGuides'))}
            {row('grid', t('canvasK1.snapGrid'))}
            {row('smart', t('draw.actions.smartGuides'))}
            <p className="k-field-hint k-key-words">{t('canvasK1.snapAltHint')}</p>
          </Popover.Content>
        </Popover.Portal>
      </Popover.Root>
    </span>
  );
}

export function RectRadiusField() {
  const { t } = useTranslation();
  const c = useController();
  const r = useApp((s) => s.rectRadius);
  return (
    <label className="k-inline-field" title={t('canvasK1.cornerRadiusHint')}>
      {t('canvasK1.cornerRadius')}
      <NumberInput value={r} min={0} max={100} step={0.5} decimals={1} unit={t('units.mm')} ariaLabel={t('canvasK1.cornerRadius')} onCommit={(v) => c.store.setState({ rectRadius: Math.max(0, v) })} />
    </label>
  );
}

export function ManualTripleChip() {
  const { t } = useTranslation();
  const c = useController();
  const triple = useApp((s) => s.manualTriple);
  return (
    <Segmented<'single' | 'triple'>
      ariaLabel={t('canvasK1.manualMode')}
      value={triple ? 'triple' : 'single'}
      options={[
        { value: 'single', label: t('canvasK1.manualSingle') },
        { value: 'triple', label: t('canvasK1.manualTriple'), description: t('canvasK1.manualTripleHint') },
      ]}
      onChange={(v) => c.store.setState({ manualTriple: v === 'triple' })}
    />
  );
}

export function KnifeOverlapField() {
  const { t } = useTranslation();
  const c = useController();
  const v = useApp((s) => s.knifeOverlap);
  return (
    <label className="k-inline-field" title={t('canvasK1.knifeOverlapHint')}>
      {t('canvasK1.knifeOverlap')}
      <NumberInput value={v} min={0} max={3} step={0.1} decimals={1} unit={t('units.mm')} ariaLabel={t('canvasK1.knifeOverlap')} onCommit={(x) => c.store.setState({ knifeOverlap: Math.max(0, Math.min(3, x)) })} />
    </label>
  );
}
