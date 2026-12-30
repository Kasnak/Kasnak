// MA-01: the machine picker. A search field, the generic profiles first, then my machines (and the
// design's own), then brand → model grouped by class (home, home multi-needle, commercial,
// industrial). Each model shows its needles, formats, largest sewing field and "unverified" when
// the specifications were not confirmed; its notes (assumed format…) are the tooltip. Used by the
// Design panel (in a popover, `MachineMenu`), the top bar's machine popover and the welcome dialog.

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import * as Popover from '@radix-ui/react-popover';
import { ChevronDown, ChevronRight } from 'lucide-react';
import type { MachineProfile } from '@kasnak/engine-api';
import { useApp } from '../app/context';
import { coarsePointer, openWithoutKeyboard } from '../app/device';
import { formatLength, unitSymbol } from '../lib/units';
import { useLengthUnit } from '../components/common/useLengthUnit';
import { GENERIC_BRAND, groupByClass, largestHoop, machineMatches, machineName } from './machineList';

export interface MachineBrowserProps {
  /** Id of the chosen machine. */
  value: string | null;
  onPick: (m: MachineProfile) => void;
  /** My machines. */
  mine?: MachineProfile[];
  /** The design's own machine when it is in neither list. */
  fromDesign?: MachineProfile | null;
  autoFocus?: boolean;
}

export function MachineBrowser({ value, onPick, mine = [], fromDesign = null, autoFocus }: MachineBrowserProps) {
  const { t, i18n } = useTranslation();
  const machines = useApp((s) => s.machines);
  const unit = useLengthUnit();
  const [query, setQuery] = useState('');
  const current = machines.find((m) => m.id === value);
  // The brand of the chosen machine starts open.
  const [open, setOpen] = useState<Set<string>>(() => new Set(current && current.brand !== GENERIC_BRAND ? [`${current.class ?? 'other'}|${current.brand}`] : []));
  const q = query.trim();
  const shown = (list: MachineProfile[]) => (q ? list.filter((m) => machineMatches(m, q, machineName(t, m))) : list);
  const generic = shown(machines.filter((m) => m.brand === GENERIC_BRAND));
  const own = shown(mine);
  const design = fromDesign ? shown([fromDesign]) : [];
  const classes = groupByClass(shown(machines));
  const size = (m: MachineProfile) => {
    const h = largestHoop(m);
    if (!h) return '';
    const f = (v: number) => formatLength(v, unit, { locale: i18n.language, decimals: 0 });
    return ` · ${t('machineList.largest', { size: `${f(h.width)} × ${f(h.height)} ${t(`units.${unitSymbol(unit)}`)}` })}`;
  };
  const option = (m: MachineProfile, main: string) => (
    <button
      key={m.id}
      type="button"
      className={`k-option${m.id === value ? ' selected' : ''}`}
      aria-current={m.id === value ? 'true' : undefined}
      title={m.notes || undefined}
      onClick={() => onPick(m)}
    >
      <span className="k-option-main">{main}</span>
      <span className="k-option-sub">
        {t('machine.needles', { count: m.needles })}
        {m.heads && m.heads > 1 ? ` · ${t('machineList.heads', { count: m.heads })}` : ''} · {m.formats.map((f) => f.toUpperCase()).join(', ')}
        {size(m)}
        {m.unverified ? ` · ${t('machineList.unverified')}` : ''}
      </span>
    </button>
  );
  const heading = (text: string) => <h5 className="k-machine-class">{text}</h5>;
  const toggle = (key: string) =>
    setOpen((prev) => {
      const next = new Set(prev);
      if (!next.delete(key)) next.add(key);
      return next;
    });

  return (
    <div className="k-machine-browser">
      <input
        type="search"
        className="k-input"
        aria-label={t('machineList.search')}
        placeholder={t('machineList.searchPlaceholder')}
        value={query}
        autoFocus={autoFocus}
        onChange={(e) => setQuery(e.target.value)}
      />
      <div className="k-option-list k-machine-list" role="group" aria-label={t('machine.machine')}>
        {generic.length > 0 && (
          <>
            {heading(t('machineList.generic'))}
            {generic.map((m) => option(m, machineName(t, m)))}
          </>
        )}
        {own.length > 0 && (
          <>
            {heading(t('myMachines.title'))}
            {own.map((m) => option(m, machineName(t, m)))}
          </>
        )}
        {design.length > 0 && (
          <>
            {heading(t('myMachines.fromDesign'))}
            {design.map((m) => option(m, machineName(t, m)))}
          </>
        )}
        {classes.map((g) => (
          <section key={g.cls} aria-label={t(`machineList.class.${g.cls}`)}>
            {heading(t(`machineList.class.${g.cls}`))}
            {g.brands.map(({ brand, models }) => {
              const key = `${g.cls}|${brand}`;
              const expanded = !!q || open.has(key);
              return (
                <div key={key} className="k-machine-brand">
                  <button type="button" className="k-machine-brand-btn" aria-expanded={expanded} onClick={() => toggle(key)}>
                    {expanded ? <ChevronDown size={13} aria-hidden /> : <ChevronRight size={13} aria-hidden />}
                    {brand}
                    <span className="k-muted"> · {t('machineList.models', { count: models.length })}</span>
                  </button>
                  {expanded && models.map((m) => option(m, m.model))}
                </div>
              );
            })}
          </section>
        ))}
        {q && !generic.length && !own.length && !design.length && !classes.length && <p className="k-field-hint">{t('machineList.none', { query: q })}</p>}
      </div>
    </div>
  );
}

/** A button with the chosen machine's name that opens the picker in a popover (Design panel). */
export function MachineMenu({ label, ...props }: MachineBrowserProps & { label: string }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger className="k-select k-machine-trigger" aria-label={`${t('machine.machine')}: ${label}`}>
        <span>{label}</span>
        <ChevronDown size={14} aria-hidden />
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content className="k-popover k-machine-popover" align="start" sideOffset={6} collisionPadding={8} onOpenAutoFocus={openWithoutKeyboard}>
          <MachineBrowser
            {...props}
            autoFocus={!coarsePointer()}
            onPick={(m) => {
              props.onPick(m);
              setOpen(false);
            }}
          />
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
