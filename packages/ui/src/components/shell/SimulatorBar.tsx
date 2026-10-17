// Sew-out simulator: play / pause / step / speed / scrubber over the planned stitch stream
// (renderer `progress` option = number of commands drawn).

import { useEffect, useMemo, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { Pause, Play, SkipBack, SkipForward, StepBack, StepForward, X } from 'lucide-react';
import { useApp, useController } from '../../app/context';
import { decodeBuffer, stitchesBefore } from '../../lib/stitchBuffer';
import { formatInt } from '../../lib/format';
import { Select } from '../common/controls';

const SPEEDS = [15, 60, 200, 800, 3000];

export function SimulatorBar() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const sim = useApp((s) => s.simulator);
  const pattern = useApp((s) => s.pattern);
  const decoded = useMemo(() => (pattern ? decodeBuffer(pattern.buffer) : null), [pattern]);
  const total = decoded?.count ?? 0;
  const raf = useRef(0);
  const totalStitches = useMemoStitches(decoded);

  const set = (patch: Partial<typeof sim>) => c.store.setState({ simulator: { ...c.store.getState().simulator, ...patch } });

  useEffect(() => {
    if (!sim.playing) return;
    let last = performance.now();
    let acc = 0;
    const tick = (now: number) => {
      const s = c.store.getState().simulator;
      acc += ((now - last) / 1000) * s.speed;
      last = now;
      const step = Math.floor(acc);
      if (step > 0) {
        acc -= step;
        const next = Math.min(total, s.progress + step);
        set({ progress: next, playing: next < total });
        if (next >= total) return;
      }
      raf.current = requestAnimationFrame(tick);
    };
    raf.current = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf.current);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sim.playing, total]);

  if (!sim.open) return null;
  const progress = Math.min(sim.progress, total);
  const idx = Math.max(0, progress - 1);
  const block = decoded && total ? decoded.block[idx] : 0;
  const thread = pattern?.threads[block];
  const stitchNo = decoded ? stitchesBefore(decoded, progress) : 0;

  const step = (n: number) => set({ playing: false, progress: Math.max(0, Math.min(total, progress + n)) });

  return (
    <div className="k-simulator" role="region" aria-label={t('sim.title')} onPointerDown={(e) => e.stopPropagation()}>
      <div className="k-sim-controls">
        <button type="button" className="k-icon-btn small" aria-label={t('sim.start')} title={t('sim.start')} onClick={() => set({ progress: 0, playing: false })}>
          <SkipBack size={15} />
        </button>
        <button type="button" className="k-icon-btn small" aria-label={t('sim.stepBack')} title={t('sim.stepBack')} onClick={(e) => step(e.shiftKey ? -100 : -1)}>
          <StepBack size={15} />
        </button>
        <button
          type="button"
          className="k-icon-btn k-sim-play"
          aria-label={sim.playing ? t('sim.pause') : t('sim.play')}
          title={sim.playing ? t('sim.pause') : t('sim.play')}
          onClick={() => set({ playing: !sim.playing, progress: !sim.playing && progress >= total ? 0 : progress })}
        >
          {sim.playing ? <Pause size={17} /> : <Play size={17} />}
        </button>
        <button type="button" className="k-icon-btn small" aria-label={t('sim.stepForward')} title={t('sim.stepForward')} onClick={(e) => step(e.shiftKey ? 100 : 1)}>
          <StepForward size={15} />
        </button>
        <button type="button" className="k-icon-btn small" aria-label={t('sim.end')} title={t('sim.end')} onClick={() => set({ progress: total, playing: false })}>
          <SkipForward size={15} />
        </button>
      </div>
      <input
        type="range"
        className="k-slider k-sim-scrubber"
        aria-label={t('sim.position')}
        min={0}
        max={total}
        step={1}
        value={progress}
        onChange={(e) => set({ progress: Number(e.target.value), playing: false })}
      />
      <div className="k-sim-info">
        {thread && <span className="k-swatch small" style={{ background: thread.color }} title={thread.name} />}
        <span className="k-sim-thread">{thread?.name ?? ''}</span>
        <span className="k-sim-count">
          {t('sim.stitchOf', { n: formatInt(stitchNo, i18n.language), total: formatInt(totalStitches, i18n.language) })}
        </span>
      </div>
      <Select
        ariaLabel={t('sim.speed')}
        value={String(sim.speed)}
        options={SPEEDS.map((s) => ({ value: String(s), label: t('sim.speedValue', { n: s }) }))}
        onChange={(v) => set({ speed: Number(v) })}
      />
      <button type="button" className="k-icon-btn small" aria-label={t('sim.close')} title={t('sim.close')} onClick={() => set({ open: false, playing: false })}>
        <X size={15} />
      </button>
    </div>
  );
}

function useMemoStitches(decoded: ReturnType<typeof decodeBuffer> | null): number {
  return useMemo(() => (decoded ? stitchesBefore(decoded, decoded.count) : 0), [decoded]);
}
