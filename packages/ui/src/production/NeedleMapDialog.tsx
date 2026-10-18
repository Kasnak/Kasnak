// Needle map (CO-14): which needle sews each thread on a multi-needle machine. The machine strip
// shows what is threaded on every needle (remembered per machine); "Suggest" keeps threads that
// are already on the machine and puts new ones on free needles, so the job needs as little
// rethreading as possible. Apply = one undo step (+ optionally remember the new threading).

import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Check, CircleDot, Eraser, Wand2 } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { machineLabel } from '../app/labels';
import { Modal } from '../components/common/Modal';
import { Select } from '../components/common/controls';
import { viewPalette } from './colorways';
import { CheckRow } from './controls';
import { designMachine, markLoaded, padLoads, needleCount, needleMatch, rethreadNeeded, setLoads, setNeedles, suggestNeedles, usedSlots } from './needles';

export function NeedleMapDialog({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const c = useController();
  const design = useApp((s) => s.design);
  const machine = useApp(designMachine);
  const count = useApp(needleCount);
  const palette = useApp(viewPalette);
  const machineId = machine?.id ?? '';
  const stored = useApp((s) => s.production.needleLoads[machineId]);
  const loads = useMemo(() => padLoads(stored, count), [stored, count]);
  const slots = useMemo(() => (design ? usedSlots(design) : []), [design]);
  const [needles, setLocal] = useState<number[]>(() => {
    const cur = design?.settings.needles ?? [];
    const filled = palette.map((_, i) => cur[i] ?? 0);
    // Nothing assigned yet: start from the suggestion.
    return filled.some((n) => n > 0) ? filled : suggestNeedles(slots, palette, loads, count).needles;
  });
  const [remember, setRemember] = useState(true);
  if (!design) return null;
  const rethread = rethreadNeeded(needles, palette, loads);
  const kept = slots.filter((s) => needles[s] > 0 && needleMatch(loads[needles[s] - 1], palette[s])).length;
  const unassigned = slots.filter((s) => !(needles[s] > 0)).length;
  const invalid = slots.filter((s) => needles[s] > count).length;
  const multi = count > 1;

  const suggest = () => {
    const plan = suggestNeedles(slots, palette, loads, count);
    setLocal(plan.needles);
    if (plan.overflow) c.toast('warning', t('prod.needles.overflow', { count }));
  };
  const apply = async () => {
    const ok = await setNeedles(c, needles);
    if (remember && machineId) markLoaded(c, machineId, count, needles, palette);
    if (ok || remember) onClose();
  };

  return (
    <Modal
      open
      onClose={onClose}
      title={t('prod.needles.title')}
      description={machine ? t('prod.needles.description', { machine: machineLabel(t, machine), count }) : undefined}
      size="lg"
      footer={
        <>
          <button type="button" className="k-btn ghost" onClick={onClose}>
            {t('common.cancel')}
          </button>
          <button type="button" className="k-btn primary" disabled={!multi || invalid > 0} onClick={() => void apply()}>
            <Check size={15} aria-hidden /> {t('prod.needles.apply')}
          </button>
        </>
      }
    >
      {!multi ? (
        <p className="k-banner info">{t('prod.needles.single')}</p>
      ) : (
        <div className="k-prod-needles">
          <div className="k-prod-needle-strip" role="list" aria-label={t('prod.needles.machine')}>
            {Array.from({ length: count }, (_, k) => {
              const n = k + 1;
              const load = loads[k];
              const wanted = slots.filter((s) => needles[s] === n);
              const want = wanted.length ? palette[wanted[0]] : null;
              const ok = want ? needleMatch(load, want) : true;
              return (
                <div key={n} role="listitem" className={`k-prod-needle${want ? ' used' : ''}${want && !ok ? ' rethread' : ''}`} title={load ? `${load.code ?? ''} ${load.name}`.trim() : t('prod.needles.empty')}>
                  <span className="k-prod-needle-no">{n}</span>
                  <span className="k-prod-needle-spool" style={{ background: load?.color ?? 'transparent' }} aria-label={load ? load.name : t('prod.needles.empty')} />
                  {want && <span className="k-prod-needle-want" style={{ background: want.color }} aria-label={t('prod.needles.wants', { name: want.name })} />}
                </div>
              );
            })}
          </div>
          <p className="k-field-hint">{t('prod.needles.stripHint')}</p>
          <table className="k-prod-table">
            <thead>
              <tr>
                <th scope="col">{t('prod.needles.thread')}</th>
                <th scope="col">{t('prod.needles.needle')}</th>
                <th scope="col">{t('prod.needles.status')}</th>
              </tr>
            </thead>
            <tbody>
              {slots.map((slot) => {
                const th = palette[slot];
                const n = needles[slot] ?? 0;
                const onMachine = n > 0 && needleMatch(loads[n - 1], th);
                return (
                  <tr key={slot}>
                    <td>
                      <span className="k-swatch small" style={{ background: th.color }} aria-hidden /> {th.code ? `${th.code} · ` : ''}
                      {th.name}
                    </td>
                    <td>
                      <Select
                        ariaLabel={t('prod.needles.needleFor', { name: th.name })}
                        value={String(n)}
                        options={[{ value: '0', label: '—' }, ...Array.from({ length: Math.max(count, n) }, (_, k) => ({ value: String(k + 1), label: t('prod.needles.needleN', { n: k + 1 }) }))]}
                        onChange={(v) => setLocal((cur) => cur.map((x, i) => (i === slot ? Number(v) : x)))}
                      />
                    </td>
                    <td className={onMachine ? 'k-prod-ok' : 'k-prod-warn'}>
                      {n === 0 ? t('prod.needles.none') : n > count ? t('prod.needles.tooHigh', { count }) : onMachine ? t('prod.needles.loaded') : t('prod.needles.toThread')}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
          <p className="k-prod-summary" role="status">
            {t('prod.needles.summary', { kept, rethread: rethread.length })}
            {unassigned > 0 && <> · {t('prod.needles.unassigned', { count: unassigned })}</>}
          </p>
          <div className="k-inline-actions">
            <button type="button" className="k-btn small" onClick={suggest}>
              <Wand2 size={14} aria-hidden /> {t('prod.needles.suggest')}
            </button>
            <button type="button" className="k-btn ghost small" onClick={() => setLocal(palette.map(() => 0))}>
              <Eraser size={14} aria-hidden /> {t('prod.needles.clear')}
            </button>
            <button type="button" className="k-btn ghost small" disabled={!loads.some(Boolean)} onClick={() => machineId && setLoads(c, machineId, loads.map(() => null))}>
              <CircleDot size={14} aria-hidden /> {t('prod.needles.forget')}
            </button>
          </div>
          <CheckRow label={t('prod.needles.remember')} checked={remember} onChange={setRemember} />
        </div>
      )}
    </Modal>
  );
}
