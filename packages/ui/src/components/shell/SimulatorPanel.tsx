// Sewing simulator (D-41): a docked panel under the canvas. Machine-timed playback (the total
// equals the engine's time estimate), speeds ×1…×50 and Max, events (colour change / stop with
// the next thread, trims), navigation by stitch / object / colour, a scrubber coloured by thread
// blocks, follow-needle, recent-stitch highlight, optional needle sound and video export.

import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  ChevronFirst,
  ChevronLast,
  Clapperboard,
  LoaderCircle,
  Pause,
  Play,
  Rewind,
  FastForward,
  SkipBack,
  SkipForward,
  StepBack,
  StepForward,
  X,
} from 'lucide-react';
import type { Point } from '@kasnak/engine-api';
import { useApp, useAppStore, useController } from '../../app/context';
import { clockText, objectAt, timeAt } from '../../lib/sim';
import { CMD_COLOR_CHANGE, CMD_JUMP, CMD_STITCH, CMD_STOP, CMD_TRIM, stitchesBefore } from '../../lib/stitchBuffer';
import { errorMessage, formatInt, safeFileStem } from '../../lib/format';
import { worldToScreen } from '../../lib/view';
import { NeedleSound, soundSupported } from '../../lib/simSound';
import { mp4Supported, recordSewOut, type VideoFormat } from '../../lib/simVideo';
import { currentHoop, documentName, EMPTY_THREADS } from '../../store/store';
import { Modal } from '../common/Modal';
import { Segmented, Select, Switch } from '../common/controls';
import { SimPinActions } from '../../decor/SimPinActions'; // ui-decor (K5)
import { currentFabricPieces } from '../../decor/fabric'; // ui-decor (K5, AP-07)

export const SIM_SPEEDS = [1, 2, 5, 10, 50, 0] as const;

function reducedMotion(): boolean {
  try {
    return typeof window.matchMedia === 'function' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  } catch {
    return false;
  }
}

export function SimulatorPanel() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const store = useAppStore();
  const sim = useApp((s) => s.simulator);
  const pattern = useApp((s) => s.simPattern ?? s.pattern); // ui-k45 (glyphLayout / hooping preview): one hooping's stream
  const threads = pattern?.threads ?? EMPTY_THREADS;
  const machine = useApp((s) => s.machines.find((m) => m.id === s.design?.settings.machine) ?? null);
  const data = useMemo(() => (pattern ? c.simData() : null), [pattern, machine, c]);
  const objects = useApp((s) => s.design?.objects);
  const starts = useApp((s) => s.simObjectStarts);
  const sound = useRef<NeedleSound | null>(null);
  const [exporting, setExporting] = useState(false);

  // object ranges when the pattern changes while open
  useEffect(() => {
    if (sim.open && pattern) void c.loadSimObjects();
  }, [sim.open, pattern, c]);

  // playback loop
  useEffect(() => {
    if (!sim.playing) return;
    let last = performance.now();
    let raf = 0;
    const tick = (now: number) => {
      const dt = Math.min(0.1, (now - last) / 1000);
      last = now;
      const r = c.simAdvance(dt, now);
      const s = store.getState();
      if (s.simulator.sound && r.stitches > 0) {
        sound.current ??= new NeedleSound();
        sound.current.setVolume(s.simulator.volume);
        sound.current.play(r.stitches, dt);
      }
      if (s.simulator.follow && r.needle) followNeedle(r.needle);
      if (s.simulator.playing) raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sim.playing]);
  useEffect(() => () => sound.current?.dispose(), []);

  const followNeedle = (p: Point) => {
    const s = store.getState();
    const sp = worldToScreen(s.view, s.viewport, p);
    const w = s.viewport.width;
    const h = s.viewport.height;
    const inside = sp.x > w * 0.25 && sp.x < w * 0.75 && sp.y > h * 0.25 && sp.y < h * 0.75;
    if (inside) return;
    const k = reducedMotion() ? 1 : 0.12;
    c.setView({ ...s.view, centerX: s.view.centerX + (p.x - s.view.centerX) * k, centerY: s.view.centerY + (p.y - s.view.centerY) * k });
  };

  if (!sim.open || !data) return null;
  const { decoded, timeline } = data;
  const total = decoded.count;
  const progress = Math.min(sim.progress, total);
  const idx = Math.min(total - 1, Math.max(0, Math.floor(progress) - (progress >= total ? 1 : 0)));
  const thread = threads[decoded.block[idx] ?? 0];
  const stitchNo = stitchesBefore(decoded, Math.floor(progress));
  const totalStitches = stitchesBefore(decoded, total);
  const elapsed = timeAt(timeline, progress);
  const kind = decoded.kind[Math.min(total - 1, Math.floor(progress))];
  const kindKey = kind === CMD_STITCH ? 'stitch' : kind === CMD_JUMP ? 'jump' : kind === CMD_TRIM ? 'trim' : kind === CMD_COLOR_CHANGE ? 'color' : kind === CMD_STOP ? 'stop' : 'end';
  const obj = objectAt(starts, progress);
  const objName = obj ? objects?.find((o) => o.id === obj.id)?.name : null;
  const set = (patch: Partial<typeof sim>) => store.setState({ simulator: { ...store.getState().simulator, ...patch } });

  return (
    <section className="k-sim-panel" aria-label={t('sim.title')}>
      <div className="k-sim-row">
        <div className="k-sim-transport" role="group" aria-label={t('sim.transport')}>
          <IconBtn label={t('sim.start')} keys="Home" onClick={() => c.simSeek(0)} icon={<ChevronFirst size={16} />} />
          <IconBtn label={t('sim.prevColor')} keys="Shift+↑" onClick={() => c.simJumpColor(-1)} icon={<Rewind size={15} />} />
          <IconBtn label={t('sim.prevObject')} keys="↑" onClick={() => c.simJumpObject(-1)} icon={<SkipBack size={15} />} />
          <IconBtn label={t('sim.stepBack')} keys="← · Shift ±10 · Ctrl ±100" onClick={() => c.simStep(-1)} icon={<StepBack size={15} />} />
          <button type="button" className="k-icon-btn k-sim-play" aria-label={sim.event ? t('sim.continue') : sim.playing ? t('sim.pause') : t('sim.play')} title={`${sim.playing ? t('sim.pause') : t('sim.play')} (Space)`} onClick={() => c.simTogglePlay()}>
            {sim.playing ? <Pause size={18} /> : <Play size={18} />}
          </button>
          <IconBtn label={t('sim.stepForward')} keys="→" onClick={() => c.simStep(1)} icon={<StepForward size={15} />} />
          <IconBtn label={t('sim.nextObject')} keys="↓" onClick={() => c.simJumpObject(1)} icon={<SkipForward size={15} />} />
          <IconBtn label={t('sim.nextColor')} keys="Shift+↓" onClick={() => c.simJumpColor(1)} icon={<FastForward size={15} />} />
          <IconBtn label={t('sim.end')} keys="End" onClick={() => c.simSeek(total)} icon={<ChevronLast size={16} />} />
        </div>
        <Segmented<string>
          ariaLabel={t('sim.speed')}
          value={String(sim.speed)}
          options={SIM_SPEEDS.map((v) => ({ value: String(v), label: v === 0 ? t('sim.max') : `×${v}` }))}
          onChange={(v) => set({ speed: Number(v) })}
        />
        <div className="k-grow" />
        <button type="button" className="k-btn small ghost" disabled={exporting} title={t('sim.exportVideo')} onClick={() => setExporting(true)}>
          <Clapperboard size={14} aria-hidden /> {t('sim.exportVideo')}
        </button>
        <button type="button" className="k-icon-btn small" aria-label={t('sim.close')} title={t('sim.close')} onClick={() => c.openSimulator(false)}>
          <X size={15} />
        </button>
      </div>
      <SimScrubber />
      {/* ui-decor (K5): trim / stop / tie-off / split at the needle (SM-03, SM-04) */}
      <SimPinActions />
      <div className="k-sim-row k-sim-status" aria-live="off">
        <div className="k-sim-info">
          <span className="k-sim-time" title={t('sim.timeHint')}>
            {clockText(elapsed)} <span className="k-muted">/ −{clockText(timeline.total - elapsed)}</span>
          </span>
          <span>{t('sim.stitchOf', { n: formatInt(stitchNo, i18n.language), total: formatInt(totalStitches, i18n.language) })}</span>
          <span className="k-sim-kind">{t(`sim.kinds.${kindKey}`)}</span>
          {thread && (
            <span className="k-sim-thread">
              <span className="k-swatch small" style={{ background: thread.color }} aria-hidden /> {thread.name}
            </span>
          )}
          {objName && <span className="k-muted k-sim-object">{objName}</span>}
        </div>
        <div className="k-sim-opts">
          <label className="k-sim-opt">
            <Switch checked={sim.follow} label={t('sim.follow')} onChange={(v) => set({ follow: v })} /> {t('sim.follow')}
          </label>
          <label className="k-sim-opt">
            <Switch checked={sim.highlight} label={t('sim.highlight')} onChange={(v) => set({ highlight: v })} /> {t('sim.highlight')}
          </label>
          {c.engine.features.realisticRender && (
            <label className="k-sim-opt">
              <Switch checked={sim.realistic} label={t('sim.realistic')} onChange={(v) => set({ realistic: v })} /> {t('sim.realistic')}
            </label>
          )}
          <label className="k-sim-opt">
            <Switch checked={sim.autoContinue} label={t('sim.autoContinue')} onChange={(v) => set({ autoContinue: v })} /> {t('sim.autoContinue')}
          </label>
          {soundSupported() && (
            <span className="k-sim-opt">
              <Switch checked={sim.sound} label={t('sim.sound')} onChange={(v) => set({ sound: v })} /> {t('sim.sound')}
              {sim.sound && (
                <input type="range" className="k-slider k-sim-volume" aria-label={t('sim.volume')} min={0} max={1} step={0.05} value={sim.volume} onChange={(e) => set({ volume: Number(e.target.value) })} />
              )}
            </span>
          )}
        </div>
      </div>
      {exporting && <VideoExportDialog onClose={() => setExporting(false)} />}
    </section>
  );
}

function IconBtn({ label, keys, onClick, icon }: { label: string; keys: string; onClick: () => void; icon: React.ReactNode }) {
  return (
    <button type="button" className="k-icon-btn small" aria-label={label} title={`${label} (${keys})`} onClick={onClick}>
      {icon}
    </button>
  );
}

/** Scrubber: thread-coloured blocks, ticks at stops and colour changes, click / drag to seek. */
export function SimScrubber() {
  const { t } = useTranslation();
  const c = useController();
  const progress = useApp((s) => s.simulator.progress);
  const pattern = useApp((s) => s.simPattern ?? s.pattern); // ui-k45 (glyphLayout / hooping preview)
  const data = useMemo(() => (pattern ? c.simData() : null), [pattern, c]);
  const ref = useRef<HTMLDivElement>(null);
  const dragging = useRef(false);
  if (!data || !pattern) return null;
  const total = Math.max(1, data.decoded.count);
  const seekAt = (clientX: number) => {
    const r = ref.current?.getBoundingClientRect();
    if (!r || r.width <= 0) return;
    c.simSeek(Math.round(((clientX - r.left) / r.width) * total));
  };
  return (
    <div
      ref={ref}
      className="k-sim-scrubber"
      role="slider"
      tabIndex={0}
      aria-label={t('sim.position')}
      aria-valuemin={0}
      aria-valuemax={total}
      aria-valuenow={Math.round(progress)}
      onPointerDown={(e) => {
        dragging.current = true;
        (e.currentTarget as Element).setPointerCapture?.(e.pointerId);
        seekAt(e.clientX);
      }}
      onPointerMove={(e) => dragging.current && seekAt(e.clientX)}
      onPointerUp={() => (dragging.current = false)}
    >
      {data.blocks.map((b, i) => (
        <span
          key={i}
          className="k-sim-block"
          style={{ left: `${(b.start / total) * 100}%`, width: `${((b.end - b.start) / total) * 100}%`, background: pattern.threads[b.block]?.color ?? '#888' }}
          title={pattern.threads[b.block]?.name}
        />
      ))}
      {data.events
        .filter((e) => e.kind === 'stop')
        .map((e) => (
          <span key={e.index} className="k-sim-tick" style={{ left: `${(e.index / total) * 100}%` }} title={t('sim.kinds.stop')} />
        ))}
      <span className="k-sim-played" style={{ width: `${(Math.min(progress, total) / total) * 100}%` }} />
      <span className="k-sim-thumb" style={{ left: `${(Math.min(progress, total) / total) * 100}%` }} />
    </div>
  );
}

/** Colour change / stop card over the canvas (waiting for Continue, or during auto-continue). */
export function SimEventCard() {
  const { t } = useTranslation();
  const c = useController();
  const sim = useApp((s) => s.simulator);
  const pattern = useApp((s) => s.simPattern ?? s.pattern); // ui-k45 (glyphLayout / hooping preview)
  const design = useApp((s) => s.design);
  const starts = useApp((s) => s.simObjectStarts);
  const data = useMemo(() => (pattern ? c.simData() : null), [pattern, c]);
  if (!sim.open || !data || !pattern) return null;
  const cur = Math.floor(sim.progress);
  const kind = data.decoded.kind[cur];
  const ev = sim.event ?? (sim.autoContinue && (kind === CMD_COLOR_CHANGE || kind === CMD_STOP) ? { kind: kind === CMD_COLOR_CHANGE ? ('color' as const) : ('stop' as const), index: cur } : null);
  if (!ev) return null;
  let body: React.ReactNode;
  if (ev.kind === 'color') {
    const next = pattern.threads[data.decoded.block[ev.index + 1] ?? data.decoded.block[ev.index] + 1] ?? pattern.threads[data.decoded.block[ev.index]];
    body = (
      <>
        <strong>{t('sim.changeThread')}</strong>
        {next && (
          <span className="k-sim-next">
            <span className="k-swatch" style={{ background: next.color }} aria-hidden />
            {next.name}
            {(next.brand || next.code) && <span className="k-muted"> {[next.brand, next.code].filter(Boolean).join(' ')}</span>}
          </span>
        )}
      </>
    );
  } else {
    // Object-aware: an appliqué stops for placing, then trimming the fabric.
    const o = objectAt(starts, ev.index);
    const obj = o ? design?.objects.find((x) => x.id === o.id) : undefined;
    let msg = t('sim.stopGeneric');
    if (obj?.stitch.type === 'applique' && o) {
      const before = data.events.filter((e) => e.kind === 'stop' && e.index >= o.start && e.index < ev.index).length;
      msg = before === 0 ? t('sim.stopPlace') : t('sim.stopTrim');
    }
    body = (
      <>
        <strong>{t('sim.machineStop')}</strong>
        <span>{msg}</span>
      </>
    );
  }
  return (
    <div className="k-sim-event" role="status">
      {body}
      {sim.event && (
        <div className="k-sim-event-actions">
          <button type="button" className="k-btn primary small" autoFocus onClick={() => c.simTogglePlay()}>
            <Play size={14} aria-hidden /> {t('sim.continue')}
          </button>
          <label className="k-sim-opt">
            <Switch checked={sim.autoContinue} label={t('sim.autoContinue')} onChange={(v) => c.store.setState({ simulator: { ...c.store.getState().simulator, autoContinue: v } })} />
            {t('sim.autoContinue')}
          </label>
        </div>
      )}
    </div>
  );
}

/** "Export video…": speed, format, size, title card → MP4 or GIF (desktop: save dialog, web: download). */
function VideoExportDialog({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const c = useController();
  const name = useApp((s) => documentName(s, t('app.untitled')));
  const hoop = useApp(currentHoop);
  const fabric = useApp((s) => s.fabricColor);
  const bounds = useApp((s) => s.bounds);
  const [speed, setSpeed] = useState('50');
  const [chosen, setFormat] = useState<VideoFormat>('mp4');
  const [mp4, setMp4] = useState(true);
  const format = mp4 ? chosen : 'gif';
  const [height, setHeight] = useState<Record<VideoFormat, string>>({ mp4: '720', gif: '480' });
  const h = Number(height[format]);
  const w = 2 * Math.round((h * 8) / 9);
  useEffect(() => {
    let open = true;
    void mp4Supported(1280, 720).then((yes) => open && setMp4(yes));
    return () => void (open = false);
  }, []);
  const [title, setTitle] = useState(true);
  const [progress, setProgress] = useState<number | null>(null);
  const abort = useRef<AbortController | null>(null);
  const start = async () => {
    const data = c.simData();
    const pattern = c.store.getState().simPattern ?? c.store.getState().pattern; // ui-k45 (glyphLayout / hooping preview)
    if (!data || !pattern) return;
    abort.current = new AbortController();
    setProgress(0);
    const rects = Object.values(bounds);
    const union = rects.length
      ? { min: { x: Math.min(...rects.map((r) => r.min.x)), y: Math.min(...rects.map((r) => r.min.y)) }, max: { x: Math.max(...rects.map((r) => r.max.x)), y: Math.max(...rects.map((r) => r.max.y)) } }
      : null;
    try {
      const bytes = await recordSewOut(
        pattern,
        data.timeline,
        union,
        {
          format,
          width: w,
          height: h,
          speed: Number(speed),
          title: title ? name : null,
          subtitle: title ? t('sim.videoSubtitle', { time: clockText(data.timeline.total) }) : undefined,
          fabric,
          hoop: hoop ? { width: hoop.width, height: hoop.height } : null,
          realistic: c.engine.features.realisticRender,
          // ui-decor (K5, AP-07): appliqué fabric laid down at each placement stop (realistic video)
          fabrics: c.engine.features.realisticRender ? currentFabricPieces(c) : null,
        },
        setProgress,
        abort.current.signal,
      );
      const saved = await c.root.host
        .saveFile({ title: t('sim.exportVideo'), defaultName: `${safeFileStem(name, 'design')}-sew-out.${format}`, filters: [{ name: format.toUpperCase(), extensions: [format] }], data: bytes })
        .catch((e) => c.toast('error', t('errors.export', { message: errorMessage(e) })));
      if (saved) c.toast('success', t('export.done', { name: saved.name }));
      onClose();
    } catch (e) {
      if ((e as Error)?.name !== 'AbortError') c.toast('error', t('sim.videoFailed'));
      setProgress(null);
    }
  };
  const busy = progress !== null;
  return (
    <Modal
      open
      onClose={() => {
        abort.current?.abort();
        onClose();
      }}
      title={t('sim.exportVideo')}
      description={t('sim.videoDescription')}
      size="sm"
      footer={
        busy ? (
          <button type="button" className="k-btn ghost" onClick={() => abort.current?.abort()}>
            {t('common.cancel')}
          </button>
        ) : (
          <>
            <button type="button" className="k-btn ghost" onClick={onClose}>
              {t('common.cancel')}
            </button>
            <button type="button" className="k-btn primary" onClick={() => void start()}>
              <Clapperboard size={15} aria-hidden /> {t('sim.record')}
            </button>
          </>
        )
      }
    >
      {busy ? (
        <div className="k-sim-recording">
          <LoaderCircle size={16} className="k-spin" aria-hidden /> {t('sim.recording')}
          <progress max={1} value={progress ?? 0} aria-label={t('sim.recording')} />
        </div>
      ) : (
        <div className="k-sim-video-options">
          <label className="k-inline-field">
            {t('sim.speed')}
            <Select<string> ariaLabel={t('sim.speed')} value={speed} options={['10', '20', '50', '100', '0'].map((v) => ({ value: v, label: v === '0' ? t('sim.max') : `×${v}` }))} onChange={setSpeed} />
          </label>
          <div className="k-inline-field">
            {t('export.format')}
            <Segmented<VideoFormat> ariaLabel={t('export.format')} value={format} options={(mp4 ? ['mp4', 'gif'] as const : ['gif'] as const).map((v) => ({ value: v, label: v.toUpperCase() }))} onChange={setFormat} />
          </div>
          {!mp4 && <p className="k-field-hint">{t('sim.videoUnsupported')}</p>}
          <label className="k-inline-field">
            {t('sim.videoSize')}
            <Select<string> ariaLabel={t('sim.videoSize')} value={height[format]} options={format === 'gif' ? [{ value: '480', label: '854 × 480' }, { value: '720', label: '1280 × 720' }] : [{ value: '720', label: '1280 × 720' }, { value: '1080', label: '1920 × 1080' }]} onChange={(v) => setHeight({ ...height, [format]: v })} />
          </label>
          <label className="k-sim-opt">
            <Switch checked={title} label={t('sim.titleCard')} onChange={setTitle} /> {t('sim.titleCard')}
          </label>
          <p className="k-field-hint">{t('sim.videoLength', { time: clockText(((c.simData()?.timeline.total ?? 0) / (Number(speed) || Math.max(1, (c.simData()?.timeline.total ?? 0) / 20))) + (title ? 2 : 0) + 1.5) })}</p>
        </div>
      )}
    </Modal>
  );
}
