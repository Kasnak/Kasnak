// LT-20 monogram designer: pick a layout, type the initials, choose fonts, size, ornament, frame and
// colours — the monogram previews live on the design (real letter sizes measured by the engine);
// "Add monogram" adds editable text objects + elements as one group, one undo step. "My styles"
// keep every choice but the initials for reuse.

import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { X } from 'lucide-react';
import { FRAMES, MONOGRAM_LAYOUTS, ORNAMENTS, getLayout, type FrameStitch, type MonogramLayoutId } from '@kasnak/elements';
import { useApp, useAppShallow, useController } from '../app/context';
import { Segmented, Select } from '../components/common/controls';
import { NumberInput } from '../components/common/NumberInput';
import { cmdLabel } from '../app/labels';
import { embedMyFont, fontFromKey, fontKey, fontName, prettyFontName } from '../lettering/fonts';
import type { Design, FontRef } from '@kasnak/engine-api';
import { FloatPanel } from './FramePanel';
import { ThreadPicker } from './ThreadPicker';
import { layoutPreview } from './previews';
import { buildForm, defaultForm, formFromStyle, measureLetters, monogramCommands, normaliseLetters, styleFromForm, unmeasured, type MonogramForm } from './monogram';
import { elementsStore, useElements } from './state';
import { openPanel } from './actions';
import { setStyles } from './prefs';

export function MonogramPanel({ layout }: { layout: MonogramLayoutId }) {
  const { t } = useTranslation();
  const c = useController();
  const lang = useApp((s) => s.language);
  const fonts = useAppShallow((s) => ({ builtin: s.fonts.builtin, system: s.fonts.system }));
  const revision = useApp((s) => s.doc.revision);
  const styles = useElements((s) => s.styles);
  const myFonts = useApp((s) => s.lettering.myFonts);
  const designFonts = useAppShallow((s) => embeddedFonts(s.design));
  const L = (n: { en: string; tr: string }) => (lang === 'tr' ? n.tr : n.en);
  const [form, setForm] = useState<MonogramForm>(() => defaultForm(layout, fonts.builtin));
  const [centre] = useState(() => {
    const s = c.store.getState();
    return { x: s.view.centerX, y: s.view.centerY };
  });
  const [measured, setMeasured] = useState(0);
  const [measuring, setMeasuring] = useState(false);
  const [styleName, setStyleName] = useState<string | null>(null);
  const applied = useRef(false);
  const def = getLayout(form.layout)!;
  const patch = (p: Partial<MonogramForm>) => setForm((f) => ({ ...f, ...p }));
  const chooseLayout = (id: MonogramLayoutId) =>
    setForm((f) => {
      const next = defaultForm(id, fonts.builtin, { height: f.height, colours: f.colours });
      return { ...next, letters: normaliseLetters(f.letters || next.letters, id, lang) || next.letters };
    });

  // opened again with another layout (library tile, key)
  useEffect(() => {
    if (layout !== form.layout) chooseLayout(layout);
  }, [layout]); // only when the panel is asked for another layout

  // measure letters not seen yet, then rebuild
  useEffect(() => {
    const need = unmeasured(c, form);
    if (!need.length) return;
    let live = true;
    setMeasuring(true);
    void measureLetters(c, need).then(() => {
      if (!live) return;
      setMeasuring(false);
      setMeasured((n) => n + 1);
    });
    return () => {
      live = false;
    };
  }, [c, form]);

  // live preview
  useEffect(() => {
    if (!form.letters) {
      elementsStore(c).setState({ previewBox: null });
      c.cancelPreview();
      return;
    }
    c.previewBuild((d) => {
      const built = buildForm(c, form, centre);
      // the monogram's box, dashed on the canvas overlay (elements/ElementsLayer.tsx)
      elementsStore(c).setState({ previewBox: built.objects.length ? built.bounds : null });
      return c.batch(monogramCommands(d, built, form.letters, c.t, lang === 'tr' ? 'tr' : 'en').commands, cmdLabel('elements.cmd.monogram'));
    });
  }, [c, form, centre, measured, revision]);

  useEffect(
    () => () => {
      elementsStore(c).setState({ previewBox: null });
      if (!applied.current) c.cancelPreview();
    },
    [c],
  );

  const close = () => openPanel(c, null);
  const apply = async () => {
    if (!form.letters) return;
    applied.current = true;
    const ids: string[] = [];
    const ok = await c.exec(
      (d) => {
        const plan = monogramCommands(d, buildForm(c, form, centre), form.letters, c.t, lang === 'tr' ? 'tr' : 'en');
        ids.push(...plan.ids);
        return c.batch(plan.commands, cmdLabel('elements.cmd.monogram'));
      },
      { select: ids },
    );
    if (ok) elementsStore(c).setState({ panel: null });
    else applied.current = false;
  };

  // Fonts: the design's embedded fonts, my fonts (embedded when chosen), Kasnak's built-in fonts, system fonts.
  const fontOptions = useMemo(() => {
    const g = (k: string) => t(`elements.monogram.fontGroups.${k}`);
    const opts: { value: string; label: string; group: string }[] = [
      ...designFonts.map((f) => ({ value: fontKey(f), label: fontName(f, myFonts), group: g('design') })),
      ...myFonts.filter((m) => !designFonts.some((f) => f.source === 'embedded' && f.asset === m.asset)).map((m) => ({ value: `m:${m.id}`, label: m.name, group: g('mine') })),
      ...fonts.builtin.map((n) => ({ value: fontKey({ source: 'builtin', name: n }), label: prettyFontName(n), group: g('builtin') })),
      ...fonts.system.map((f) => ({ value: fontKey({ source: 'system', family: f, bold: false, italic: false }), label: f, group: g('system') })),
    ];
    // a font chosen here that is not listed yet (a my font just embedded)
    for (const f of [form.font, form.sideFont]) if (f && !opts.some((o) => o.value === fontKey(f))) opts.unshift({ value: fontKey(f), label: fontName(f, myFonts), group: g('design') });
    return opts;
  }, [fonts, designFonts, myFonts, form.font, form.sideFont, t]);
  const chooseFont = async (v: string, which: 'font' | 'sideFont') => {
    let f: FontRef | null = null;
    if (v.startsWith('m:')) {
      const mine = myFonts.find((m) => `m:${m.id}` === v);
      f = mine ? await embedMyFont(c, mine) : null;
      if (!f) return;
    } else if (v) f = fontFromKey(v);
    if (which === 'font') {
      if (f) patch({ font: f });
    } else patch({ sideFont: f });
  };
  const ornamentOptions = [
    { value: '', label: t('elements.monogram.none') },
    ...ORNAMENTS.filter((o) => o.role).map((o) => ({ value: o.id, label: `${L(o.name)} (${t(`elements.monogram.roles.${o.role}`)})` })),
  ];
  const frameOptions = [{ value: '', label: t('elements.monogram.none') }, ...FRAMES.map((f) => ({ value: f.id, label: L(f.name) }))];
  const hasSide = form.layout === 'classic' || form.layout === 'stacked';
  const hasAccent = form.layout !== 'couple';
  const frameDef = FRAMES.find((f) => f.id === form.frame);

  return (
    <FloatPanel
      title={t('elements.monogram.title')}
      onClose={close}
      className="k-el-mono"
      footer={
        <>
          <button type="button" className="k-btn ghost" onClick={close}>
            {t('elements.monogram.cancel')}
          </button>
          <button type="button" className="k-btn primary" disabled={!form.letters} onClick={() => void apply()}>
            {t('elements.monogram.apply')}
          </button>
        </>
      }
    >
      {styles.length > 0 && (
        <div className="k-el-styles" role="group" aria-label={t('elements.monogram.styles')}>
          {styles.map((st) => (
            <span key={st.id} className="k-el-style">
              <button type="button" className="k-el-cat" onClick={() => setForm(formFromStyle(st, normaliseLetters(form.letters, st.layout, lang)))}>
                {st.name}
              </button>
              <button
                type="button"
                className="k-el-style-x"
                aria-label={t('elements.monogram.removeStyle', { name: st.name })}
                onClick={() =>
                  setStyles(
                    c,
                    styles.filter((x) => x.id !== st.id),
                  )
                }
              >
                <X size={11} aria-hidden />
              </button>
            </span>
          ))}
        </div>
      )}
      <div className="k-el-layouts" role="radiogroup" aria-label={t('elements.monogram.layout')}>
        {MONOGRAM_LAYOUTS.map((l) => (
          <button key={l.id} type="button" role="radio" aria-checked={form.layout === l.id} className={`k-el-frame${form.layout === l.id ? ' on' : ''}`} title={L(l.hint)} onClick={() => chooseLayout(l.id)}>
            <img src={layoutPreview(l.id)} alt="" />
            <span>{L(l.name)}</span>
          </button>
        ))}
      </div>
      <p className="k-el-hint">{L(def.hint)}</p>
      <div className="k-el-row">
        <label htmlFor="k-el-initials">{t('elements.monogram.initials')}</label>
        <input
          id="k-el-initials"
          className="k-input k-el-initials"
          value={form.letters}
          placeholder={t('elements.monogram.initialsPlaceholder', { sample: def.sample })}
          maxLength={def.letters.max * 2}
          autoComplete="off"
          spellCheck={false}
          onChange={(e) => patch({ letters: normaliseLetters(e.target.value, form.layout, lang) })}
        />
      </div>
      {!form.letters && <p className="k-el-hint">{t('elements.monogram.typeInitials')}</p>}
      <div className="k-el-row">
        <label htmlFor="k-el-font">{t('elements.monogram.font')}</label>
        <Select id="k-el-font" ariaLabel={t('elements.monogram.font')} value={fontKey(form.font)} options={fontOptions} onChange={(v) => void chooseFont(v, 'font')} />
      </div>
      {hasSide && (
        <div className="k-el-row">
          <label htmlFor="k-el-side">{t('elements.monogram.sideFont')}</label>
          <Select
            id="k-el-side"
            ariaLabel={t('elements.monogram.sideFont')}
            value={form.sideFont ? fontKey(form.sideFont) : ''}
            options={[{ value: '', label: t('elements.monogram.sameFont') }, ...fontOptions]}
            onChange={(v) => void chooseFont(v, 'sideFont')}
          />
        </div>
      )}
      <div className="k-el-row">
        <label htmlFor="k-el-height">{t('elements.monogram.size')}</label>
        <NumberInput id="k-el-height" ariaLabel={t('elements.monogram.size')} value={form.height} min={6} max={200} step={1} decimals={1} unit="mm" onPreview={(v) => patch({ height: v })} onCommit={(v) => patch({ height: v })} />
      </div>
      <div className="k-el-row">
        <label htmlFor="k-el-orn">{t('elements.monogram.ornament')}</label>
        <Select id="k-el-orn" ariaLabel={t('elements.monogram.ornament')} value={form.ornament ?? ''} options={ornamentOptions} onChange={(v) => patch({ ornament: v || null })} />
      </div>
      <div className="k-el-row">
        <label htmlFor="k-el-frame">{t('elements.monogram.frame')}</label>
        <Select id="k-el-frame" ariaLabel={t('elements.monogram.frame')} value={form.frame ?? ''} options={frameOptions} onChange={(v) => patch({ frame: v || null, frameMargin: null })} />
      </div>
      {frameDef && (
        <>
          <div className="k-el-row">
            <label htmlFor="k-el-fmargin">{t('elements.monogram.frameMargin')}</label>
            <NumberInput
              id="k-el-fmargin"
              ariaLabel={t('elements.monogram.frameMargin')}
              value={form.frameMargin ?? frameDef.margin}
              min={0}
              max={30}
              step={0.5}
              decimals={1}
              unit="mm"
              onPreview={(v) => patch({ frameMargin: v })}
              onCommit={(v) => patch({ frameMargin: v })}
            />
          </div>
          <div className="k-el-row">
            <span>{t('elements.monogram.frameStitch')}</span>
            <Segmented
              ariaLabel={t('elements.monogram.frameStitch')}
              value={form.frameStitch}
              onChange={(v: FrameStitch) => patch({ frameStitch: v })}
              options={(['satin', 'bean', 'run'] as const).map((v) => ({ value: v, label: t(`elements.frame.stitches.${v}`) }))}
            />
          </div>
        </>
      )}
      <h4 className="k-el-sub">{t('elements.monogram.colours')}</h4>
      <ThreadPicker label={t('elements.monogram.letters')} value={form.colours.letters} onChange={(v) => v && patch({ colours: { ...form.colours, letters: v } })} />
      {hasAccent && <ThreadPicker label={t('elements.monogram.accent')} value={form.colours.accent} onChange={(v) => v && patch({ colours: { ...form.colours, accent: v } })} />}
      {(form.ornament || form.layout === 'couple') && (
        <ThreadPicker label={t('elements.monogram.ornamentColour')} value={form.colours.ornament} ownLabel={t('elements.monogram.ownColours')} onChange={(v) => patch({ colours: { ...form.colours, ornament: v } })} />
      )}
      {form.frame && <ThreadPicker label={t('elements.monogram.frameColour')} value={form.colours.frame} onChange={(v) => v && patch({ colours: { ...form.colours, frame: v } })} />}
      {measuring && <p className="k-el-hint" aria-live="polite">{t('elements.monogram.measuring')}</p>}
      <div className="k-el-save-style">
        {styleName === null ? (
          <button type="button" className="k-btn ghost small" onClick={() => setStyleName(L(def.name))}>
            {t('elements.monogram.saveStyle')}
          </button>
        ) : (
          <form
            onSubmit={(e) => {
              e.preventDefault();
              const name = styleName.trim();
              if (!name) return;
              const old = styles.find((x) => x.name.toLocaleLowerCase() === name.toLocaleLowerCase());
              setStyles(c, [styleFromForm(form, name, old?.id), ...styles.filter((x) => x.id !== old?.id)]);
              c.toast('success', c.t('elements.monogram.styleSaved', { name }));
              setStyleName(null);
            }}
          >
            <input className="k-input" aria-label={t('elements.monogram.styleName')} value={styleName} autoFocus onChange={(e) => setStyleName(e.target.value)} />
            <button type="submit" className="k-btn small">
              {t('elements.save.save')}
            </button>
          </form>
        )}
      </div>
      <p className="k-el-hint">{t('elements.monogram.note')}</p>
    </FloatPanel>
  );
}

/** Embedded fonts used by the design's text objects (stable references, one per asset). */
function embeddedFonts(d: Design | null): FontRef[] {
  const out: FontRef[] = [];
  for (const o of d?.objects ?? []) {
    const f = o.shape.type === 'text' ? o.shape.font : null;
    if (f && f.source === 'embedded' && !out.some((x) => x.source === 'embedded' && x.asset === f.asset)) out.push(f);
  }
  return out;
}
