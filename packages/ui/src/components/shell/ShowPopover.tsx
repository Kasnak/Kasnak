// "Show" popover (CV-10 display filters, CV-09 thread look, CV-23 density map, CV-16 garment
// underlay, CV-04 grid): one place in the view area of the status bar for everything the canvas can
// show. Filters apply to the active tab. The View menu repeats them (`ShowMenuItems`).

import { useTranslation } from 'react-i18next';
import * as Popover from '@radix-ui/react-popover';
import * as Menu from '@radix-ui/react-dropdown-menu';
import { Check, Eye } from 'lucide-react';
import { FABRIC_COLORS as GARMENT_COLORS, GARMENTS, getGarment } from '@kasnak/garments';
import { useApp, useController } from '../../app/context';
import { useShortcut } from '../../app/useActions';
import { Select, Switch } from '../common/controls';
import { setDisplay, setGarment, setHistoryOpen } from '../../shell/install';
import { activeFilterCount } from '../../shell/display';
import type { DisplayFilters } from '../../shell/prefs';
import { DensityLegend } from './CanvasLayers';

const FILTERS: { key: keyof DisplayFilters; label: string; hint?: string }[] = [
  { key: 'stitches', label: 'shell.show.stitches' },
  { key: 'outlines', label: 'shell.show.outlines' },
  { key: 'needlePoints', label: 'shell.show.needlePoints' },
  { key: 'connectors', label: 'shell.show.connectors' },
  { key: 'markers', label: 'shell.show.markers' },
  { key: 'threadLook', label: 'shell.show.threadLook', hint: 'shell.show.threadLookHint' },
];

export function ShowButton() {
  const { t } = useTranslation();
  const c = useController();
  const open = useApp((s) => s.showOpen);
  const display = useApp((s) => s.display);
  const n = activeFilterCount(display);
  return (
    <Popover.Root open={open} onOpenChange={(o) => c.store.setState({ showOpen: o })}>
      <Popover.Trigger asChild>
        <button
          type="button"
          className={`k-status-show${n ? ' on' : ''}`}
          aria-label={n ? `${t('shell.show.button')} — ${t('shell.show.filtersOn', { count: n })}` : t('shell.show.button')}
          title={t('shell.show.title')}
        >
          <Eye size={14} aria-hidden />
          <span className="k-status-show-label">{t('shell.show.button')}</span>
          {n > 0 && <span className="k-badge accent">{n}</span>}
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content className="k-popover k-show-popover" side="top" align="end" sideOffset={6} collisionPadding={8}>
          <ShowPanel />
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

function Row({ label, hint, checked, onChange, disabled, shortcut }: { label: string; hint?: string; checked: boolean; onChange: (v: boolean) => void; disabled?: boolean; shortcut?: string }) {
  return (
    <div className={`k-show-row${disabled ? ' disabled' : ''}`}>
      <span className="k-show-label">
        {label}
        {hint && <span className="k-show-hint">{hint}</span>}
      </span>
      {shortcut && <kbd className="k-kbd">{shortcut}</kbd>}
      <Switch checked={checked} onChange={onChange} label={label} disabled={disabled} />
    </div>
  );
}

function ShowPanel() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const display = useApp((s) => s.display);
  const showGrid = useApp((s) => s.showGrid);
  const garment = useApp((s) => s.garment);
  const renderMode = useApp((s) => s.renderMode);
  const densityOk = typeof c.engine.densityGrid === 'function';
  const jumpsKey = useShortcut('view.jumps');
  const gridKey = useShortcut('view.grid');
  const lang = i18n.language.startsWith('tr') ? 'tr' : 'en';
  const g = getGarment(garment.garmentId) ?? GARMENTS[0];
  return (
    <div className="k-show-panel">
      <h4 className="k-popover-title">{t('shell.show.title')}</h4>
      {FILTERS.map((f) => (
        <Row
          key={f.key}
          label={t(f.label)}
          hint={f.hint ? t(f.hint) : undefined}
          checked={display[f.key]}
          disabled={f.key === 'threadLook' && renderMode === 'realistic'}
          shortcut={f.key === 'connectors' ? jumpsKey : undefined}
          onChange={(v) => setDisplay(c, { [f.key]: v } as Partial<DisplayFilters>)}
        />
      ))}
      <Row label={t('view.grid')} checked={showGrid} shortcut={gridKey} onChange={(v) => c.setPref('showGrid', v)} />
      <div className="k-show-sep" />
      <Row
        label={t('shell.show.density')}
        hint={densityOk ? t('shell.show.densityHint') : t('shell.show.densityUnavailable')}
        checked={display.density && densityOk}
        disabled={!densityOk}
        onChange={(v) => setDisplay(c, { density: v })}
      />
      {display.density && densityOk && <DensityLegend inline />}
      <div className="k-show-sep" />
      <Row label={t('shell.garment.show')} checked={garment.on} onChange={(v) => setGarment(c, { on: v })} />
      {garment.on && (
        <div className="k-garment-form">
          <label className="k-show-field">
            <span>{t('shell.garment.item')}</span>
            <Select
              ariaLabel={t('shell.garment.item')}
              value={garment.garmentId}
              options={GARMENTS.map((x) => ({ value: x.id, label: x.name[lang] }))}
              onChange={(id) => {
                const ng = getGarment(id);
                setGarment(c, { garmentId: id, placementId: ng?.placements[0]?.id ?? '', color: ng?.defaultColors[0] ?? garment.color });
              }}
            />
          </label>
          <label className="k-show-field">
            <span>{t('shell.garment.placement')}</span>
            <Select
              ariaLabel={t('shell.garment.placement')}
              value={garment.placementId}
              options={g.placements.map((p) => ({ value: p.id, label: p.name[lang] }))}
              onChange={(id) => setGarment(c, { placementId: id })}
            />
          </label>
          <div className="k-show-field">
            <span>{t('shell.garment.colour')}</span>
            <div className="k-garment-colours" role="radiogroup" aria-label={t('shell.garment.colour')}>
              {[...new Set([...g.defaultColors, ...GARMENT_COLORS.map((f) => f.hex)])].slice(0, 14).map((hex) => {
                const name = GARMENT_COLORS.find((f) => f.hex === hex)?.name[lang] ?? hex;
                return (
                  <button
                    key={hex}
                    type="button"
                    role="radio"
                    aria-checked={garment.color === hex}
                    aria-label={name}
                    title={name}
                    className={`k-garment-swatch${garment.color === hex ? ' on' : ''}`}
                    style={{ background: hex }}
                    onClick={() => setGarment(c, { color: hex })}
                  >
                    {garment.color === hex && <Check size={12} aria-hidden />}
                  </button>
                );
              })}
            </div>
          </div>
          <label className="k-show-field">
            <span>{t('shell.garment.opacity')}</span>
            <input
              type="range"
              className="k-slider"
              min={0.2}
              max={1}
              step={0.05}
              value={garment.opacity}
              aria-label={t('shell.garment.opacity')}
              onChange={(e) => setGarment(c, { opacity: Number(e.target.value) })}
            />
          </label>
          <p className="k-show-hint">{t('shell.garment.hint')}</p>
        </div>
      )}
      <p className="k-show-hint k-show-foot">{t('shell.show.perTab')}</p>
    </div>
  );
}

/** The same switches as check items for the View menu. */
export function ShowMenuItems() {
  const { t } = useTranslation();
  const c = useController();
  const display = useApp((s) => s.display);
  const garment = useApp((s) => s.garment);
  const historyOpen = useApp((s) => s.historyOpen);
  const densityOk = typeof c.engine.densityGrid === 'function';
  const historyKey = useShortcut('view.history');
  const item = (checked: boolean, label: string, onChange: () => void, shortcut?: string) => (
    <Menu.CheckboxItem key={label} className="k-menu-item" checked={checked} onCheckedChange={onChange} onSelect={(e) => e.preventDefault()}>
      <span className="k-menu-icon">{checked && <Check size={15} aria-hidden />}</span>
      <span className="k-menu-label">{label}</span>
      {shortcut && <span className="k-menu-shortcut">{shortcut}</span>}
    </Menu.CheckboxItem>
  );
  return (
    <>
      {item(display.stitches, t('shell.show.stitches'), () => setDisplay(c, { stitches: !display.stitches }))}
      {item(display.outlines, t('shell.show.outlines'), () => setDisplay(c, { outlines: !display.outlines }))}
      {item(display.needlePoints, t('shell.show.needlePoints'), () => setDisplay(c, { needlePoints: !display.needlePoints }))}
      {item(display.markers, t('shell.show.markers'), () => setDisplay(c, { markers: !display.markers }))}
      {item(display.threadLook, t('shell.show.threadLook'), () => setDisplay(c, { threadLook: !display.threadLook }))}
      {densityOk && item(display.density, t('shell.show.density'), () => setDisplay(c, { density: !display.density }))}
      {item(garment.on, t('shell.show.garment'), () => setGarment(c, { on: !garment.on }))}
      {item(historyOpen, t('shell.history.title'), () => setHistoryOpen(c, !historyOpen), historyKey)}
    </>
  );
}
