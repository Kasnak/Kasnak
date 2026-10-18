// Hoop choice in the Design panel (HO-03): the machine's hoops, "My hoops" and the design's own
// hoop, a favourite star, a favourites-only filter, and "Add hoop" (name, size, rectangle / oval).
// A user hoop is copied into the design when chosen (D-44).

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Plus, Star, Trash2 } from 'lucide-react';
import type { Hoop } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { currentMachine } from '../../store/store';
import { formatLength } from '../../lib/units';
import { addUserHoop, chooseHoop, hoopChoices, hoopInputErrors, newUserHoop, removeUserHoop, setHoopPrefs, toggleFavouriteHoop, type HoopChoice, type HoopShape } from '../../lib/userHoops';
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
  const group = (x: HoopChoice) => (x.source === 'mine' ? t('hoops.mine') : x.source === 'design' ? t('hoops.fromDesign') : undefined);
  const isFav = !!current?.favourite;

  return (
    <>
      <FieldRow label={t('machine.hoop')} htmlFor="k-hoop">
        <div className="k-inline-controls">
          <Select
            id="k-hoop"
            ariaLabel={t('machine.hoop')}
            value={currentId}
            options={shown.map((x) => ({ value: x.hoop.id, label: label(x), group: group(x) }))}
            onChange={(v) => {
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
        </div>
      </FieldRow>
      {current && current.source !== 'machine' && <p className="k-field-hint">{t('hoops.customHint', { size: size(current.hoop) })}</p>}
      {prefs.favourites.length > 0 && (
        <SwitchRow label={t('hoops.favouritesOnly')} checked={prefs.favouritesOnly} onChange={(v) => setHoopPrefs(c, { favouritesOnly: v })} />
      )}
      {adding ? (
        <AddHoopForm
          onCancel={() => setAdding(false)}
          onAdd={(h) => {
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

function AddHoopForm({ onAdd, onCancel }: { onAdd: (h: Hoop) => void; onCancel: () => void }) {
  const { t } = useTranslation();
  const [name, setName] = useState('');
  const [width, setWidth] = useState(200);
  const [height, setHeight] = useState(200);
  const [shape, setShape] = useState<HoopShape>('rect');
  const [tried, setTried] = useState(false);
  const errors = hoopInputErrors(name, width, height);
  const submit = () => {
    setTried(true);
    if (errors.length) return;
    onAdd(newUserHoop(name, width, height, shape));
  };
  return (
    <form
      className="k-inline-form"
      aria-label={t('hoops.add')}
      onSubmit={(e) => {
        e.preventDefault();
        submit();
      }}
    >
      <div className="k-field">
        <label className="k-field-label" htmlFor="k-new-hoop-name">
          {t('hoops.name')}
        </label>
        <input id="k-new-hoop-name" className="k-input" value={name} placeholder={t('hoops.namePlaceholder')} onChange={(e) => setName(e.target.value)} autoFocus />
      </div>
      <div>
        <NumberField label={t('hoops.width')} value={width} min={20} max={500} step={1} decimals={0} unit={t('units.mm')} hardMax={1500} onCommit={setWidth} />
        <NumberField label={t('hoops.height')} value={height} min={20} max={500} step={1} decimals={0} unit={t('units.mm')} hardMax={1500} onCommit={setHeight} />
      </div>
      <FieldRow label={t('hoops.shape')} stacked>
        <Segmented<HoopShape>
          ariaLabel={t('hoops.shape')}
          value={shape}
          options={[
            { value: 'rect', label: t('hoops.rect') },
            { value: 'oval', label: t('hoops.oval') },
          ]}
          onChange={setShape}
        />
      </FieldRow>
      {tried && errors.length > 0 && (
        <p className="k-field-error" role="alert">
          {errors.map((e) => t(e)).join(' ')}
        </p>
      )}
      <div className="k-inline-actions">
        <button type="submit" className="k-btn small primary">
          {t('hoops.addAndUse')}
        </button>
        <button type="button" className="k-btn ghost small" onClick={onCancel}>
          {t('common.cancel')}
        </button>
      </div>
    </form>
  );
}
