// AR-17 "Add frame": a non-modal panel over the canvas; every change previews live on the design
// (engine preview), "Add frame" applies one undo step, Esc / Cancel restore the design view.

import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { X } from 'lucide-react';
import { FRAMES, getFrame, type FrameStitch } from '@kasnak/elements';
import type { Polyline, Thread } from '@kasnak/engine-api';
import { useApp, useAppShallow, useController } from '../app/context';
import { IconButton, Segmented } from '../components/common/controls';
import { NumberInput } from '../components/common/NumberInput';
import { cmdLabel } from '../app/labels';
import { contentPoints, frameCommands, frameTarget } from './frame';
import { BUILTIN_ITEMS } from './insert';
import { itemPreview } from './previews';
import { elementsStore } from './state';
import { openPanel } from './actions';
import { ThreadPicker } from './ThreadPicker';

/** Floating panel frame shared by the frame, monogram and save panels. */
export function FloatPanel({ title, onClose, children, footer, className }: { title: string; onClose: () => void; children: ReactNode; footer: ReactNode; className?: string }) {
  const { t } = useTranslation();
  return (
    <section
      className={`k-el-float${className ? ` ${className}` : ''}`}
      role="dialog"
      aria-label={title}
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          e.preventDefault();
          e.stopPropagation();
          onClose();
        }
      }}
    >
      <header className="k-el-float-head">
        <h3>{title}</h3>
        <IconButton label={t('common.close')} onClick={onClose}>
          <X size={16} />
        </IconButton>
      </header>
      <div className="k-el-float-body">{children}</div>
      <footer className="k-el-float-foot">{footer}</footer>
    </section>
  );
}

const FRAME_ITEMS = BUILTIN_ITEMS.filter((i) => i.frame);

export function FramePanel({ frameId }: { frameId: string }) {
  const { t } = useTranslation();
  const c = useController();
  const lang = useApp((s) => s.language);
  const s = useAppShallow((st) => ({ design: st.design, selection: st.selection, bounds: st.bounds, outlines: st.outlines, activeThread: st.activeThread, revision: st.doc.revision }));
  const [frame, setFrame] = useState(frameId);
  const def = getFrame(frame) ?? FRAMES[0];
  const [margin, setMargin] = useState(def.margin);
  const [border, setBorder] = useState(def.border);
  const [stitch, setStitch] = useState<FrameStitch>('satin');
  const [thread, setThread] = useState<Thread | null>(() => s.design?.palette[s.activeThread] ?? null);
  const applied = useRef(false);
  useEffect(() => setFrame(frameId), [frameId]);
  useEffect(() => setBorder(def.border), [def]);

  const target = useMemo(() => frameTarget(s), [s.design, s.selection, s.bounds]);
  // Outlines for a tight fit: the selection's are in the store; for the whole design read them once.
  const [designOutlines, setDesignOutlines] = useState<Record<string, Polyline[]>>({});
  useEffect(() => {
    if (!target || target.selection) return;
    let live = true;
    const engine = c.engine;
    void Promise.all(target.ids.slice(0, 300).map((id) => engine.objectOutlines(id).then((l) => [id, l] as const, () => [id, [] as Polyline[]] as const))).then((pairs) => {
      if (live) setDesignOutlines(Object.fromEntries(pairs));
    });
    return () => {
      live = false;
    };
  }, [c, target]);
  const points = useMemo(() => (target ? contentPoints(target, target.selection ? s.outlines : designOutlines) : []), [target, s.outlines, designOutlines]);

  const choiceThread = (d: { palette: Thread[] }) => {
    if (!thread) return Math.min(s.activeThread, d.palette.length - 1);
    const i = d.palette.findIndex((p) => p.color.toLowerCase() === thread.color.toLowerCase() && p.name === thread.name);
    return i >= 0 ? i : thread;
  };

  // live preview of every change (and after the design changes underneath)
  useEffect(() => {
    if (!target) return;
    c.previewBuild((d) => {
      const plan = frameCommands(d, target, points, { frameId: frame, margin, border, stitch, thread: choiceThread(d) }, c.t);
      // the frame's box, dashed on the canvas overlay (elements/ElementsLayer.tsx)
      elementsStore(c).setState({ previewBox: plan?.bounds ?? null });
      return plan ? c.batch(plan.commands, cmdLabel('elements.cmd.frame')) : null;
    });
  }, [c, target, points, frame, margin, border, stitch, thread, s.revision]);

  useEffect(
    () => () => {
      elementsStore(c).setState({ previewBox: null });
      if (!applied.current) c.cancelPreview();
    },
    [c],
  );

  const close = () => openPanel(c, null);
  const apply = async () => {
    if (!target) return;
    const ids: string[] = [];
    applied.current = true;
    const ok = await c.exec(
      (d) => {
        const plan = frameCommands(d, target, points, { frameId: frame, margin, border, stitch, thread: choiceThread(d) }, c.t);
        if (!plan) return null;
        ids.push(...plan.ids);
        return c.batch(plan.commands, cmdLabel('elements.cmd.frame'));
      },
      { select: ids },
    );
    if (ok) elementsStore(c).setState({ panel: null });
    else applied.current = false;
  };

  return (
    <FloatPanel
      title={t('elements.frame.title')}
      onClose={close}
      footer={
        <>
          <button type="button" className="k-btn ghost" onClick={close}>
            {t('elements.frame.cancel')}
          </button>
          <button type="button" className="k-btn primary" disabled={!target} onClick={() => void apply()}>
            {t('elements.frame.apply')}
          </button>
        </>
      }
    >
      <p className="k-el-target">{!target ? t('elements.frame.nothing') : target.selection ? t('elements.frame.selection', { count: target.ids.length }) : t('elements.frame.design')}</p>
      <div className="k-el-frames" role="radiogroup" aria-label={t('elements.frame.shape')}>
        {FRAME_ITEMS.map((it) => (
          <button
            key={it.frame}
            type="button"
            role="radio"
            aria-checked={frame === it.frame}
            className={`k-el-frame${frame === it.frame ? ' on' : ''}`}
            title={lang === 'tr' ? it.name.tr : it.name.en}
            onClick={() => setFrame(it.frame!)}
          >
            <img src={itemPreview(it)} alt="" />
            <span>{lang === 'tr' ? it.name.tr : it.name.en}</span>
          </button>
        ))}
      </div>
      <div className="k-el-row">
        <label htmlFor="k-el-margin" title={t('elements.frame.marginHint')}>
          {t('elements.frame.margin')}
        </label>
        <NumberInput id="k-el-margin" ariaLabel={t('elements.frame.margin')} value={margin} min={0} max={30} step={0.5} decimals={1} unit="mm" onPreview={setMargin} onCommit={setMargin} />
      </div>
      <div className="k-el-row">
        <span>{t('elements.frame.stitch')}</span>
        <Segmented
          ariaLabel={t('elements.frame.stitch')}
          value={stitch}
          onChange={setStitch}
          options={(['satin', 'bean', 'run'] as const).map((v) => ({ value: v, label: t(`elements.frame.stitches.${v}`) }))}
        />
      </div>
      {stitch === 'satin' && (
        <div className="k-el-row">
          <label htmlFor="k-el-border">{t('elements.frame.border')}</label>
          <NumberInput id="k-el-border" ariaLabel={t('elements.frame.border')} value={border} min={0.8} max={8} step={0.2} decimals={1} unit="mm" onPreview={setBorder} onCommit={setBorder} />
        </div>
      )}
      <ThreadPicker label={t('elements.frame.colour')} value={thread} onChange={setThread} />
      <p className="k-el-hint">{t('elements.frame.note')}</p>
    </FloatPanel>
  );
}
