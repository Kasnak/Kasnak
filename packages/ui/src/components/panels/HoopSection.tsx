// Hoop choice in the Design panel (HO-03): the machine's hoops, "My hoops" and the design's own
// hoop, a favourite star, a favourites-only filter, and "Add hoop" / "Custom hoop…" at the end of
// the hoop menu (a standard hoop as a start, name, size in the user's unit, rectangle / oval /
// round). MA-01: machine hoops grouped as "comes with the machine", unknown, "sold separately" and
// older sizes; the sewing field of the chosen hoop; turn the hoop by 90°; my hoops can be edited
// and removed. A user hoop is copied into the design when chosen (D-44).

import { useId, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Pencil, Plus, RotateCw, Star, Trash2 } from 'lucide-react';
import type { Hoop } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { currentMachine } from '../../store/store';
import { formatLength } from '../../lib/units';
import { addUserHoop, chooseHoop, hoopChoices, hoopInputErrors, newUserHoop, removeUserHoop, saveUserHoop, setHoopPrefs, toggleFavouriteHoop, turnHoopPatch, type HoopChoice, type HoopShape } from '../../lib/userHoops';
import { cmdLabel } from '../../app/labels';
import { HOOP_PRESETS, presetHoopName } from '../../machines/hoopPresets';
import { Disclosure, FieldRow, NumberField, Segmented, Select, SwitchRow } from '../common/controls';
import { useLengthUnit } from '../common/useLengthUnit';

export function HoopSection() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const machine = useApp(currentMachine);
  const settings = useApp((s) => s.design?.settings);
  const prefs = useApp((s) => s.hoopPrefs);
  const unit = useLengthUnit();
  const [adding, setAdding] = useState(false);
  const [editing, setEditing] = useState<string | null>(null);
  if (!settings) return null;
  const all = hoopChoices(machine, settings, prefs, false);
  const shown = hoopChoices(machine, settings, prefs);
  const currentId = settings.hoop ?? machine?.hoops[0]?.id ?? '';
  const current = all.find((x) => x.hoop.id === currentId);
  const size = (h: Hoop) => {
    const f = (v: number) => formatLength(v, unit, { locale: i18n.language, decimals: 0 });
    return `${f(h.width)} × ${f(h.height)} ${unit === 'mm' ? t('units.mm') : t('units.in')}${h.shape === 'oval' ? ` · ${t('hoops.oval')}` : ''}`;
  };
  const label = (x: HoopChoice) => (x.source === 'machine' ? x.hoop.name : `${x.hoop.name} (${size(x.hoop)})`) + (x.favourite ? ' ★' : '');
  const group = (x: HoopChoice) => {
    if (x.source !== 'machine') return x.source === 'mine' ? t('hoops.mine') : t('hoops.fromDesign');
    // MA-01: what comes with the machine first, then unknown, sold separately, older sizes
    if (x.hoop.legacy) return t('machineList.hoopLegacy');
    return x.hoop.included === true ? t('machineList.hoopIncluded') : x.hoop.included === false ? t('machineList.hoopOptional') : undefined;
  };
  const isFav = !!current?.favourite;

  return (
    <>
      <FieldRow label={t('machine.hoop')} htmlFor="k-hoop">
        <div className="k-inline-controls">
          <Select
            id="k-hoop"
            ariaLabel={t('machine.hoop')}
            value={currentId}
            options={[...shown.map((x) => ({ value: x.hoop.id, label: label(x), group: group(x) })), { value: CUSTOM_HOOP, label: t('machineList.customHoop') }]}
            onChange={(v) => {
              if (v === CUSTOM_HOOP) return setAdding(true);
              const choice = all.find((x) => x.hoop.id === v);
              if (choice) void chooseHoop(c, choice);
            }}
          />
          {current && (
            <button
              type="button"
              className={`k-icon-btn small${isFav ? ' active' : ''}`}
              aria-pressed={isFav}
              aria-label={isFav ? t('hoops.unfavourite') : t('hoops.favourite')}
              title={isFav ? t('hoops.unfavourite') : t('hoops.favourite')}
              onClick={() => toggleFavouriteHoop(c, current.hoop.id)}
            >
              <Star size={14} fill={isFav ? 'currentColor' : 'none'} />
            </button>
          )}
          {current && current.hoop.width !== current.hoop.height && (
            <button
              type="button"
              className="k-icon-btn small"
              aria-label={t('machineList.turnHoop')}
              title={t('machineList.turnHoop')}
              onClick={() => void c.setSettings(turnHoopPatch(current.hoop, machine?.hoops ?? [], prefs.mine), cmdLabel('cmd.hoop'))}
            >
              <RotateCw size={14} />
            </button>
          )}
        </div>
      </FieldRow>
      {current && current.source !== 'machine' && <p className="k-field-hint">{t('hoops.customHint', { size: size(current.hoop) })}</p>}
      {current && current.source === 'machine' && <p className="k-field-hint">{t('machineList.sewingField', { size: size(current.hoop) })}</p>}
      {prefs.favourites.length > 0 && (
        <SwitchRow label={t('hoops.favouritesOnly')} checked={prefs.favouritesOnly} onChange={(v) => setHoopPrefs(c, { favouritesOnly: v })} />
      )}
      {adding ? (
        <HoopForm
          onCancel={() => setAdding(false)}
          onSave={(h) => {
            addUserHoop(c, h);
            setAdding(false);
            void chooseHoop(c, { hoop: h, source: 'mine', favourite: false });
          }}
        />
      ) : (
        <div className="k-inline-actions">
          <button type="button" className="k-btn ghost small" onClick={() => setAdding(true)}>
            <Plus size={14} aria-hidden /> {t('hoops.add')}
          </button>
        </div>
      )}
      {prefs.mine.length > 0 && (
        <Disclosure title={t('hoops.myHoops', { count: prefs.mine.length })}>
          <ul className="k-mini-list" aria-label={t('hoops.mine')}>
            {prefs.mine.map((h) => {
              const fav = prefs.favourites.includes(h.id);
              if (editing === h.id)
                return (
                  <li key={h.id}>
                    <HoopForm
                      initial={h}
                      onCancel={() => setEditing(null)}
                      onSave={(next) => {
                        setEditing(null);
                        void saveUserHoop(c, next);
                      }}
                    />
                  </li>
                );
              return (
                <li key={h.id} className={h.id === currentId ? 'current' : undefined}>
                  <span className="k-mini-main">
                    {h.name}
                    <span className="k-muted"> · {size(h)}</span>
                  </span>
                  <button
                    type="button"
                    className={`k-icon-btn small${fav ? ' active' : ''}`}
                    aria-pressed={fav}
                    aria-label={t(fav ? 'hoops.unfavouriteNamed' : 'hoops.favouriteNamed', { name: h.name })}
                    title={fav ? t('hoops.unfavourite') : t('hoops.favourite')}
                    onClick={() => toggleFavouriteHoop(c, h.id)}
                  >
                    <Star size={13} fill={fav ? 'currentColor' : 'none'} />
                  </button>
                  <button
                    type="button"
                    className="k-btn ghost small"
                    disabled={h.id === currentId}
                    onClick={() => void chooseHoop(c, { hoop: h, source: 'mine', favourite: fav })}
                  >
                    {t('hoops.use')}
                  </button>
                  <button
                    type="button"
                    className="k-icon-btn small"
                    aria-label={t('machineList.editHoopNamed', { name: h.name })}
                    title={t('machineList.editHoop')}
                    onClick={() => setEditing(h.id)}
                  >
                    <Pencil size={13} />
                  </button>
                  <button
                    type="button"
                    className="k-icon-btn small"
                    aria-label={t('hoops.removeNamed', { name: h.name })}
                    title={t('hoops.remove')}
                    onClick={() => removeUserHoop(c, h.id)}
                  >
                    <Trash2 size={13} />
                  </button>
                </li>
              );
            })}
          </ul>
          <p className="k-field-hint">{t('hoops.listHint')}</p>
        </Disclosure>
      )}
    </>
  );
}

/** Value of the hoop menu's "Custom hoop…" entry. */
const CUSTOM_HOOP = '__custom-hoop__';

type ShapeChoice = HoopShape | 'round';

/** "Add hoop" / "Custom hoop…", or editing one of my hoops (`initial`): name, size in the user's unit, shape. */
export function HoopForm({ initial, onSave, onCancel }: { initial?: Hoop; onSave: (h: Hoop) => void; onCancel: () => void }) {
  const { t, i18n } = useTranslation();
  const [name, setName] = useState(initial?.name ?? '');
  const [width, setWidth] = useState(initial?.width ?? 200);
  const [height, setHeight] = useState(initial?.height ?? 200);
  // Round = an oval with equal sides (HoopShape has no round of its own).
  const [shape, setShape] = useState<ShapeChoice>(initial?.shape === 'oval' ? (initial.width === initial.height ? 'round' : 'oval') : 'rect');
  const [tried, setTried] = useState(false);
  const round = shape === 'round';
  const h = round ? width : height;
  const errors = hoopInputErrors(name, width, h);
  const title = initial ? t('machineList.editHoop') : t('hoops.add');
  const nameId = useId(); // the add and edit forms (and the top bar's) can be open together
  const unit = useLengthUnit();
  const [preset, setPreset] = useState('');
  const mm = (v: number) => formatLength(v, unit, { locale: i18n.language, decimals: unit === 'mm' ? 0 : 2 });
  const pickPreset = (v: string) => {
    setPreset(v);
    const p = HOOP_PRESETS[Number(v)];
    if (!v || !p) return;
    setName(presetHoopName(p));
    setWidth(p.width);
    setHeight(p.height);
    setShape(p.shape === 'oval' ? (p.width === p.height ? 'round' : 'oval') : 'rect');
  };
  const submit = () => {
    setTried(true);
    if (errors.length) return;
    onSave(newUserHoop(name, width, h, round ? 'oval' : shape, initial?.id));
  };
  return (
    <form
      className="k-inline-form"
      aria-label={title}
      onSubmit={(e) => {
        e.preventDefault();
        submit();
      }}
    >
      <FieldRow label={t('machineList.preset')}>
        <Select
          ariaLabel={t('machineList.preset')}
          value={preset}
          options={[
            { value: '', label: t('machineList.presetCustom') },
            ...HOOP_PRESETS.map((p, i) => ({ value: String(i), label: `${p.name} · ${mm(p.width)} × ${mm(p.height)} ${unit === 'mm' ? t('units.mm') : t('units.in')}`, group: p.system })),
          ]}
          onChange={pickPreset}
        />
      </FieldRow>
      <div className="k-field">
        <label className="k-field-label" htmlFor={nameId}>
          {t('hoops.name')}
        </label>
        <input id={nameId} className="k-input" value={name} placeholder={t('hoops.namePlaceholder')} onChange={(e) => setName(e.target.value)} autoFocus />
      </div>
      <FieldRow label={t('hoops.shape')} stacked>
        <Segmented<ShapeChoice>
          ariaLabel={t('hoops.shape')}
          value={shape}
          options={[
            { value: 'rect', label: t('hoops.rect') },
            { value: 'oval', label: t('hoops.oval') },
            { value: 'round', label: t('machineList.round') },
          ]}
          onChange={setShape}
        />
      </FieldRow>
      <div>
        <NumberField label={round ? t('machineList.diameter') : t('hoops.width')} value={width} min={20} max={500} step={1} decimals={1} unit={t('units.mm')} hardMax={1500} onCommit={setWidth} />
        {!round && <NumberField label={t('hoops.height')} value={height} min={20} max={500} step={1} decimals={1} unit={t('units.mm')} hardMax={1500} onCommit={setHeight} />}
      </div>
      {tried && errors.length > 0 && (
        <p className="k-field-error" role="alert">
          {errors.map((e) => t(e)).join(' ')}
        </p>
      )}
      <div className="k-inline-actions">
        <button type="submit" className="k-btn small primary">
          {initial ? t('machineList.saveHoop') : t('hoops.addAndUse')}
        </button>
        <button type="button" className="k-btn ghost small" onClick={onCancel}>
          {t('common.cancel')}
        </button>
      </div>
    </form>
  );
}
