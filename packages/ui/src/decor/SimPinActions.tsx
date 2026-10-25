// ui-decor (K5): "At the needle" actions of the sewing simulator (SM-03, SM-04): insert a trim, a
// stop or a tie-off where the needle is (a pin on the object being sewn, one undo step each), or
// split that object there (engine `splitObjectAt`). The needle stays where it was.

import { useTranslation } from 'react-i18next';
import { OctagonPause, Scissors, Split } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { objectAt } from '../lib/sim';
import { pinAtNeedle, splitAtNeedle } from './pins';

export function SimPinActions() {
  const { t } = useTranslation();
  const c = useController();
  const objName = useApp((s) => {
    const r = objectAt(s.simObjectStarts, s.simulator.progress);
    const o = r ? s.design?.objects.find((x) => x.id === r.id) : undefined;
    return o ? o.name || t(`stitch.${o.stitch.type}`) : null;
  });
  const locked = useApp((s) => {
    const r = objectAt(s.simObjectStarts, s.simulator.progress);
    return !!(r && s.design?.objects.find((x) => x.id === r.id)?.locked);
  });
  const disabled = !objName || locked;
  const canSplit = typeof c.engine.splitObjectAt === 'function';
  return (
    <div className="k-sim-row k-decor-sim" role="group" aria-label={t('decor.sim.title')}>
      <span className="k-decor-sim-label">{objName ? t('decor.sim.atNeedle', { name: objName }) : t('decor.sim.title')}</span>
      <button type="button" className="k-btn ghost small" disabled={disabled} onClick={() => void pinAtNeedle(c, 'trim')} title={t('decor.sim.trimHint')}>
        <Scissors size={13} aria-hidden /> {t('decor.sim.trim')}
      </button>
      <button type="button" className="k-btn ghost small" disabled={disabled} onClick={() => void pinAtNeedle(c, 'stop')} title={t('decor.sim.stopHint')}>
        <OctagonPause size={13} aria-hidden /> {t('decor.sim.stop')}
      </button>
      <button type="button" className="k-btn ghost small" disabled={disabled} onClick={() => void pinAtNeedle(c, 'tie_off')} title={t('decor.sim.tieOffHint')}>
        <span className="k-decor-pin-glyph" aria-hidden>
          ∩
        </span>{' '}
        {t('decor.sim.tieOff')}
      </button>
      {canSplit && (
        <button type="button" className="k-btn ghost small" disabled={disabled} onClick={() => void splitAtNeedle(c)} title={t('decor.sim.splitHint')}>
          <Split size={13} aria-hidden /> {t('decor.sim.split')}
        </button>
      )}
    </div>
  );
}
