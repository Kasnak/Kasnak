// ui-hooping (K5): the hooping mode's floating panel (top left of the canvas, non-modal).
// Hoop for new hoopings · Auto layout · Add · Repeat (HO-11) · the hoopings in sewing order with
// stitches / colours (engine plan, else the UI's estimate "≈"), show-only and sew-out preview,
// order, remove · the selected hooping's place, angle, hoop and name · split settings (HO-08 overlap
// and colour edges, HO-09 registration marks, HO-10 baste each hooping) · export. Every change is
// one undo step and shows on the canvas at once.

import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ArrowDown, ArrowUp, Download, Eye, EyeOff, LayoutGrid, Play, Plus, Repeat, RotateCw, Trash2, X } from 'lucide-react';
import type { Hooping } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { NumberField, Segmented, Select, SwitchRow } from '../components/common/controls';
import { useLengthUnit } from '../components/common/useLengthUnit';
import { formatInt, formatNum } from '../lib/format';
import { formatLength } from '../lib/units';
import { hoopChoices } from '../lib/userHoops';
import { warningText } from '../app/labels';
import { currentMachine } from '../store/store';
import {
  EMPTY_HOOPINGS,
  addHooping,
  applyRepeat,
  autoLayoutHoopings,
  clearHoopings,
  commitHoopingSettings,
  endHoopingSettingsPreview,
  exitHoopingMode,
  hoopForNew,
  moveHoopingOrder,
  moveHoopingTo,
  previewHoopingSettings,
  removeHooping,
  renameHooping,
  repeatBase,
  rotateHoopingTo,
  selectHooping,
  setHoopingHoop,
  setHoopingSettings,
  setNewHoop,
  setRepeatPrefs,
  simulateHooping,
  turnHooping90,
  viewHooping,
} from './commands';
import { hoopingExportBlocker } from './export';
import { hoopingColor } from './geometry';
import { defaultRepeatStep, layoutOverlap, repeatLayout, REPEAT_MAX, REPEAT_MIN, type RepeatDirection } from './layout';
import { shownEnginePlan, uncoveredCount, warmHoopingPlan } from './plan';
import { OVERLAP_MAX, OVERLAP_MIN, hoopingSettingsOf, hoopingStore, useHooping, useHoopingDoc, useHoopingShallow } from './state';

export function hoopingLabel(t: (k: string, o?: Record<string, unknown>) => string, h: Pick<Hooping, 'name'>, i: number): string {
  return h.name?.trim() || t('hooping.nth', { n: i + 1 });
}

function useHoopSize() {
  const { t, i18n } = useTranslation();
  const unit = useLengthUnit();
  return (h: { width: number; height: number; shape?: string }) => {
    const f = (v: number) => formatLength(v, unit, { locale: i18n.language, decimals: 0 });
    return `${f(h.width)} × ${f(h.height)} ${unit === 'mm' ? t('units.mm') : t('units.in')}${h.shape === 'oval' ? ` · ${t('hoops.oval')}` : ''}`;
  };
}

export function HoopingPanel() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const tab = useApp((s) => s.activeTab);
  const doc = useHoopingDoc(tab);
  const hoopings = useApp((s) => s.design?.hoopings ?? EMPTY_HOOPINGS);
  const settings = useApp((s) => s.design?.settings);
  const revision = useApp((s) => s.doc.revision);
  const plan = useHooping((s) => (s.plan && s.plan.tab === tab && s.plan.revision === revision ? s.plan : null));
  const planBusy = useHooping((s) => s.planBusy);
  const repeatOpen = useHooping((s) => s.repeatOpen);
  // ui-k45: during a drag / overlap preview, the engine's live plan of the in-progress values
  const shown = useHoopingShallow((s) => shownEnginePlan(s, tab, revision));
  const engine = shown.plan ?? plan?.engine ?? null;
  const hs = hoopingSettingsOf(settings);
  const uncovered = shown.plan ? shown.plan.uncovered.length : uncoveredCount(plan);
  // ui-k45: warm the engine's planner once so the first drag is fast
  useEffect(() => warmHoopingPlan(c), [c]);
  const blocker = useMemo(() => hoopingExportBlocker(c), [c, plan, hoopings]); // eslint-disable-line react-hooks/exhaustive-deps
  const sel = doc.selected !== null ? hoopings[doc.selected] : undefined;

  const counts = (i: number, h: Hooping) => {
    const e = engine?.hoopings.find((p) => p.id === h.id) ?? null;
    if (e) return { stitches: e.stitch_count, colors: e.color_count, exact: true };
    if (plan?.local) return { stitches: plan.local.stitches[i] ?? 0, colors: plan.local.colors[i] ?? 0, exact: false };
    return null;
  };

  return (
    <div
      className="k-hooping-panel"
      role="dialog"
      aria-modal="false"
      aria-label={t('hooping.panel.title')}
      onKeyDown={(e) => {
        if (e.key === 'Escape' && (e.target as HTMLElement).tagName !== 'INPUT') {
          e.preventDefault();
          e.stopPropagation();
          exitHoopingMode(c);
        }
      }}
    >
      <header className="k-hooping-head">
        <div>
          <div className="k-hooping-title">{t('hooping.panel.title')}</div>
          <div className="k-hooping-sub">{hoopings.length ? t('hooping.panel.count', { count: hoopings.length }) : t('hooping.panel.none')}</div>
        </div>
        <button type="button" className="k-btn small primary" onClick={() => exitHoopingMode(c)}>
          {t('hooping.panel.done')}
        </button>
      </header>

      <HoopPicker />

      <div className="k-hooping-actions">
        <button type="button" className="k-btn small" onClick={() => void autoLayoutHoopings(c)} title={t('hooping.panel.autoHint')}>
          <LayoutGrid size={14} aria-hidden /> {t('hooping.panel.auto')}
        </button>
        <button type="button" className="k-btn small ghost" onClick={() => void addHooping(c)}>
          <Plus size={14} aria-hidden /> {t('hooping.panel.add')}
        </button>
        <button type="button" className={`k-btn small ghost${repeatOpen ? ' active' : ''}`} aria-pressed={repeatOpen} onClick={() => hoopingStore(c).setState({ repeatOpen: !repeatOpen, repeatPreview: null })}>
          <Repeat size={14} aria-hidden /> {t('hooping.panel.repeat')}
        </button>
      </div>

      {repeatOpen && <RepeatSection />}

      {hoopings.length > 0 && (
        <p className={`k-hooping-status${uncovered > 0 ? ' error' : ''}`} role="status">
          {planBusy && !engine && c.engine.hoopingPlan ? t('hooping.panel.updating') : uncovered > 0 ? t(engine ? 'hooping.panel.uncoveredAreas' : 'hooping.panel.uncoveredStitches', { count: uncovered }) : t('hooping.panel.covered')}
          {plan && !engine && plan.local && !planBusy && <span className="k-muted"> · {t('hooping.panel.estimate')}</span>}
        </p>
      )}

      {hoopings.length > 0 && (
        <ol className="k-hooping-list" aria-label={t('hooping.panel.list')}>
          {hoopings.map((h, i) => {
            const n = counts(i, h);
            const selected = doc.selected === i;
            const label = hoopingLabel(t, h, i);
            return (
              <li key={h.id} className={selected ? 'selected' : undefined}>
                <button type="button" className="k-hooping-row" aria-current={selected ? 'true' : undefined} onClick={() => selectHooping(c, selected ? null : i)}>
                  <span className="k-hooping-num" style={{ background: hoopingColor(i) }} aria-hidden>
                    {i + 1}
                  </span>
                  <span className="k-hooping-row-text">
                    <span className="k-hooping-row-name">{label}</span>
                    <span className="k-hooping-row-meta">
                      {n ? `${n.exact ? '' : '≈ '}${t('counts.stitches', { count: n.stitches, n: formatInt(n.stitches, i18n.language) })} · ${t('counts.colors', { count: n.colors })}` : '…'}
                    </span>
                  </span>
                </button>
                <span className="k-hooping-row-tools">
                  <button
                    type="button"
                    className={`k-icon-btn small${doc.view === i ? ' active' : ''}`}
                    aria-pressed={doc.view === i}
                    aria-label={t('hooping.panel.showOnly', { name: label })}
                    title={t('hooping.panel.showOnlyHint')}
                    onClick={() => viewHooping(c, doc.view === i ? null : i)}
                  >
                    {doc.view === i ? <EyeOff size={13} /> : <Eye size={13} />}
                  </button>
                  <button type="button" className="k-icon-btn small" aria-label={t('hooping.panel.simulate', { name: label })} title={t('hooping.panel.simulateHint')} onClick={() => simulateHooping(c, i)}>
                    <Play size={13} />
                  </button>
                  <button type="button" className="k-icon-btn small" aria-label={t('hooping.panel.earlier', { name: label })} title={t('hooping.panel.earlierHint')} disabled={i === 0} onClick={() => void moveHoopingOrder(c, i, -1)}>
                    <ArrowUp size={13} />
                  </button>
                  <button type="button" className="k-icon-btn small" aria-label={t('hooping.panel.later', { name: label })} title={t('hooping.panel.laterHint')} disabled={i === hoopings.length - 1} onClick={() => void moveHoopingOrder(c, i, 1)}>
                    <ArrowDown size={13} />
                  </button>
                  <button type="button" className="k-icon-btn small" aria-label={t('hooping.panel.remove', { name: label })} title={t('hooping.panel.removeHint')} onClick={() => void removeHooping(c, i)}>
                    <Trash2 size={13} />
                  </button>
                </span>
              </li>
            );
          })}
        </ol>
      )}

      {sel && doc.selected !== null && <SelectedHooping key={sel.id} index={doc.selected} h={sel} />}

      {engine && engine.warnings.length > 0 && (
        <ul className="k-hooping-warnings" aria-label={t('hooping.panel.warnings')}>
          {engine.warnings.slice(0, 6).map((w, i) => (
            <li key={i} className={w.severity}>
              {warningText(t, i18n.language, w)}
            </li>
          ))}
        </ul>
      )}
      {plan?.error && <p className="k-hooping-status error">{t('hooping.panel.planError', { message: plan.error })}</p>}

      <details className="k-hooping-settings" open={hoopings.length > 0}>
        <summary>{t('hooping.settings.title')}</summary>
        <NumberField
          label={t('hooping.settings.overlap')}
          hint={t('hooping.settings.overlapHint')}
          value={hs.overlap}
          min={OVERLAP_MIN}
          max={OVERLAP_MAX}
          step={0.5}
          decimals={1}
          unit={t('units.mm')}
          slider
          onPreview={(v) => previewHoopingSettings(c, { overlap: v })}
          onCancel={() => endHoopingSettingsPreview(c)}
          onCommit={(v) => void commitHoopingSettings(c, { overlap: v })}
        />
        <SwitchRow label={t('hooping.settings.edges')} hint={t('hooping.settings.edgesHint')} checked={hs.prefer_edges} onChange={(v) => void setHoopingSettings(c, { prefer_edges: v })} />
        <SwitchRow label={t('hooping.settings.marks')} hint={t('hooping.settings.marksHint')} checked={hs.registration_marks} onChange={(v) => void setHoopingSettings(c, { registration_marks: v })} />
        <SwitchRow label={t('hooping.settings.baste')} hint={t('hooping.settings.basteHint')} checked={hs.baste_each} onChange={(v) => void setHoopingSettings(c, { baste_each: v })} />
      </details>

      <footer className="k-hooping-foot">
        <button type="button" className="k-btn small primary" disabled={!!blocker} title={blocker ? t(blocker) : undefined} onClick={() => c.openDialog({ kind: 'export' })}>
          <Download size={14} aria-hidden /> {t('hooping.panel.export')}
        </button>
        {hoopings.length > 0 && (
          <button type="button" className="k-btn small ghost" onClick={() => void clearHoopings(c)}>
            {t('hooping.panel.clear')}
          </button>
        )}
      </footer>
      {blocker && hoopings.length > 0 && <p className="k-field-hint">{t(blocker)}</p>}
    </div>
  );
}

/** The hoop for new hoopings and the auto layout; with a selected hooping it changes that one's hoop. */
function HoopPicker() {
  const { t } = useTranslation();
  const c = useController();
  const machine = useApp(currentMachine);
  const settings = useApp((s) => s.design?.settings);
  const prefs = useApp((s) => s.hoopPrefs);
  const tab = useApp((s) => s.activeTab);
  const doc = useHoopingDoc(tab);
  const hoopings = useApp((s) => s.design?.hoopings ?? EMPTY_HOOPINGS);
  useHooping((s) => s.prefs.hoop);
  const size = useHoopSize();
  const choices = hoopChoices(machine, settings, prefs, false);
  const sel = doc.selected !== null ? hoopings[doc.selected] : undefined;
  const current = sel?.hoop ?? hoopForNew(c);
  const known = choices.some((x) => x.hoop.id === current.id);
  const options = [
    ...choices.map((x) => ({ value: x.hoop.id, label: x.source === 'machine' ? x.hoop.name : `${x.hoop.name} (${size(x.hoop)})`, group: x.source === 'mine' ? t('hoops.mine') : x.source === 'design' ? t('hoops.fromDesign') : undefined })),
    ...(known ? [] : [{ value: current.id, label: `${current.name} (${size(current)})`, group: undefined }]),
  ];
  return (
    <div className="k-field">
      <div className="k-field-row">
        <label className="k-field-label" htmlFor="k-hooping-hoop">
          {sel ? t('hooping.panel.hoopOf', { name: hoopingLabel(t, sel, doc.selected ?? 0) }) : t('hooping.panel.hoop')}
        </label>
        <div className="k-field-control">
          <Select
            id="k-hooping-hoop"
            ariaLabel={t('hooping.panel.hoop')}
            value={current.id}
            options={options}
            onChange={(v) => {
              const hoop = choices.find((x) => x.hoop.id === v)?.hoop ?? (current.id === v ? current : null);
              if (!hoop) return;
              setNewHoop(c, hoop);
              if (sel && doc.selected !== null) void setHoopingHoop(c, doc.selected, hoop);
            }}
          />
        </div>
      </div>
    </div>
  );
}

/** Place, angle and name of the selected hooping (typed values; one undo step each). */
function SelectedHooping({ index, h }: { index: number; h: Hooping }) {
  const { t } = useTranslation();
  const c = useController();
  const [name, setName] = useState(h.name ?? '');
  useEffect(() => setName(h.name ?? ''), [h.name]);
  return (
    <div className="k-hooping-selected" aria-label={t('hooping.panel.selected', { name: hoopingLabel(t, h, index) })} role="group">
      <div className="k-hooping-xy">
        <NumberField label={t('hooping.panel.x')} value={h.center.x} min={-2000} max={2000} step={1} decimals={1} unit={t('units.mm')} onCommit={(v) => void moveHoopingTo(c, index, { x: v, y: h.center.y })} />
        <NumberField label={t('hooping.panel.y')} value={h.center.y} min={-2000} max={2000} step={1} decimals={1} unit={t('units.mm')} onCommit={(v) => void moveHoopingTo(c, index, { x: h.center.x, y: v })} />
      </div>
      <div className="k-hooping-xy">
        <NumberField label={t('hooping.panel.angle')} value={h.rotation_deg} min={-180} max={180} step={1} decimals={1} unit="°" onCommit={(v) => void rotateHoopingTo(c, index, v)} />
        <button type="button" className="k-btn small ghost" onClick={() => void turnHooping90(c, index)}>
          <RotateCw size={14} aria-hidden /> {t('hooping.panel.turn')}
        </button>
      </div>
      <div className="k-field">
        <label className="k-field-label" htmlFor="k-hooping-name">
          {t('hooping.panel.name')}
        </label>
        <input
          id="k-hooping-name"
          className="k-input"
          value={name}
          placeholder={t('hooping.nth', { n: index + 1 })}
          onChange={(e) => setName(e.target.value)}
          onBlur={() => name.trim() !== (h.name ?? '') && void renameHooping(c, index, name)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') (e.target as HTMLInputElement).blur();
            if (e.key === 'Escape') {
              setName(h.name ?? '');
              e.stopPropagation();
            }
          }}
        />
      </div>
    </div>
  );
}

/** HO-11: repeat the base hooping along a line (borders); live preview with match marks. */
function RepeatSection() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const prefs = useHooping((s) => s.prefs.repeat);
  const settings = useApp((s) => s.design?.settings);
  const hoopings = useApp((s) => s.design?.hoopings ?? EMPTY_HOOPINGS);
  const tab = useApp((s) => s.activeTab);
  const doc = useHoopingDoc(tab);
  const base = useMemo(() => repeatBase(c), [c, hoopings, doc.selected]); // eslint-disable-line react-hooks/exhaustive-deps
  const overlap = layoutOverlap(hoopingSettingsOf(settings).overlap);
  const step = prefs.step ?? defaultRepeatStep(base, prefs.direction, overlap);
  const params = { count: prefs.count, direction: prefs.direction, step };

  useEffect(() => {
    hoopingStore(c).setState({ repeatPreview: repeatLayout(base, params) });
  }, [c, base, params.count, params.direction, params.step]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => () => hoopingStore(c).setState({ repeatPreview: null }), [c]);

  const close = () => hoopingStore(c).setState({ repeatOpen: false, repeatPreview: null });
  const arrow: Record<RepeatDirection, string> = { right: '→', down: '↓', left: '←', up: '↑' };
  return (
    <div className="k-hooping-repeat-panel" role="group" aria-label={t('hooping.repeat.title')}>
      <div className="k-hooping-title small">{t('hooping.repeat.title')}</div>
      <p className="k-field-hint">{t('hooping.repeat.hint')}</p>
      <NumberField label={t('hooping.repeat.count')} value={prefs.count} min={REPEAT_MIN} max={REPEAT_MAX} step={1} decimals={0} onCommit={(v) => setRepeatPrefs(c, { count: Math.round(v) })} />
      <div className="k-field">
        <div className="k-field-row stacked">
          <span className="k-field-label">{t('hooping.repeat.direction')}</span>
          <Segmented<RepeatDirection>
            ariaLabel={t('hooping.repeat.direction')}
            value={prefs.direction}
            options={(['right', 'down', 'left', 'up'] as RepeatDirection[]).map((d) => ({ value: d, label: arrow[d], title: t(`hooping.repeat.dir.${d}`) }))}
            onChange={(d) => setRepeatPrefs(c, { direction: d, step: null })}
          />
        </div>
      </div>
      <NumberField
        label={t('hooping.repeat.step')}
        hint={t('hooping.repeat.stepHint', { overlap: formatNum(overlap, i18n.language) })}
        value={step}
        min={10}
        max={1000}
        step={1}
        decimals={1}
        unit={t('units.mm')}
        onPreview={(v) => hoopingStore(c).setState({ repeatPreview: repeatLayout(base, { ...params, step: v }) })}
        onCommit={(v) => setRepeatPrefs(c, { step: v })}
      />
      <div className="k-hooping-actions end">
        <button type="button" className="k-btn small ghost" onClick={close}>
          <X size={14} aria-hidden /> {t('common.cancel')}
        </button>
        <button
          type="button"
          className="k-btn small primary"
          onClick={() => {
            void applyRepeat(c, params).then((ok) => ok && close());
          }}
        >
          {t('hooping.repeat.apply', { count: params.count })}
        </button>
      </div>
    </div>
  );
}
