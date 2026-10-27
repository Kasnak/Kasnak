// "Make embroidery font" (LT-04, D-55): pick a TrueType / OpenType font → the engine converts it
// into a `.kasfont` with automatic fixes → review every glyph and the converter's notes → save it
// to "My fonts" (and use it for the selected text). The font's licence is the user's
// responsibility; the wizard says so before anything is converted.
// ui-fn (hooping/roster/font): the body of the function panel (lettering/functions.tsx; it used to
// be a modal dialog): its steps and the letter preview stay inside the drawer, the canvas beside it
// stays usable, and the font file is still chosen in the system's own file dialog.

import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ArrowLeft, FileType, Trash2 } from 'lucide-react';
import type { Polyline, TextSpec } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { errorMessage, formatInt } from '../lib/format';
import { closeFunctionPanel } from '../functions/functionPanel';
import { addMyFont, applyFont, removeMyFont } from './fonts';
import { scratchAvailable, withScratch } from './scratch';
import { OutlinePreview } from './controls';
import { singleText } from './commands';
import { clusterPolylines } from './layout';
import { defaultStitch, newObject } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';

export const FONT_WIZARD_FN = 'lettering.fontWizard';

type Step = 'pick' | 'converting' | 'review';

interface Converted {
  file: string;
  name: string;
  bytes: Uint8Array;
  notes: string[];
}

/** Characters shown when the engine cannot list the converted font's characters. */
const GRID_CHARS = Array.from('ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789ÇĞİÖŞÜçğıöşü.,:;!?&@#-\'"()/');

/** Glyphs of a converted font, one outline set per character (measured in the scratch document). */
async function glyphGrid(c: Controller, bytes: Uint8Array): Promise<{ chars: string[]; glyphs: Map<string, Polyline[]> }> {
  return withScratch(c, async (e) => {
    await e.newDesign();
    const glyphs = new Map<string, Polyline[]>();
    if (!e.putAsset) return { chars: GRID_CHARS, glyphs };
    const asset = await e.putAsset(bytes, 'font.kasfont');
    const font = { source: 'embedded' as const, asset };
    const info = e.fontInfo ? await e.fontInfo(font).catch(() => null) : null;
    // (each character once: they key the grid)
    const chars = [...new Set((info?.chars?.length ? info.chars : GRID_CHARS).filter((ch) => ch.trim()))].slice(0, 160);
    // Probe-style: a big letter spacing keeps glyphs apart, so each cluster is one character.
    const spec: TextSpec = { text: chars.join(''), font, height_mm: 10, letter_spacing: 60, line_spacing: 1.3, baseline: { type: 'straight' }, align: 'left', glyph_stitch: 'auto', weight: 1, angle_deg: null };
    const o = newObject({ type: 'text', ...spec }, defaultStitch('satin'), 0, 'grid');
    await e.apply({ type: 'add_object', object: o, index: null });
    const lines = await e.objectOutlines(o.id);
    const clusters = clusterPolylines(lines, 12).sort((a, b) => minX(a) - minX(b));
    if (clusters.length === chars.length) chars.forEach((ch, i) => glyphs.set(ch, clusters[i]));
    return { chars, glyphs };
  });
}

const minX = (ls: Polyline[]) => Math.min(...ls.flatMap((l) => l.points.map((p) => p.x)));

export function FontWizardBody() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const myFonts = useApp((s) => s.lettering.myFonts);
  const text = useApp(singleText);
  const [step, setStep] = useState<Step>('pick');
  const [agree, setAgree] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [res, setRes] = useState<Converted | null>(null);
  const [name, setName] = useState('');
  const [grid, setGrid] = useState<{ chars: string[]; glyphs: Map<string, Polyline[]> } | null>(null);
  // A conversion that ends after the function was closed changes nothing.
  const live = useRef(true);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);
  const canConvert = typeof c.engine.convertFont === 'function';
  const close = () => closeFunctionPanel(c, FONT_WIZARD_FN);

  useEffect(() => {
    if (!res || !scratchAvailable(c)) return;
    let on = true;
    setGrid(null);
    void glyphGrid(c, res.bytes)
      .then((g) => on && setGrid(g))
      .catch(() => on && setGrid({ chars: GRID_CHARS, glyphs: new Map() }));
    return () => {
      on = false;
    };
  }, [res, c]);

  const pick = async () => {
    setError(null);
    // the system's own file dialog
    const f = await c.root.host.openFile({ title: t('lettering.wizard.pick'), filters: [{ name: t('lettering.wizard.fontFiles'), extensions: ['ttf', 'otf', 'ttc'] }] }).catch((e: unknown) => {
      if (live.current) setError(errorMessage(e));
      return null;
    });
    if (!f || !live.current) return;
    setStep('converting');
    try {
      const r = await c.engine.convertFont!(f.name, f.bytes);
      if (!live.current) return;
      setRes({ file: f.name, name: r.name, bytes: r.kasfont, notes: r.notes });
      setName(r.name);
      setStep('review');
    } catch (e) {
      if (!live.current) return;
      setError(errorMessage(e));
      setStep('pick');
    }
  };

  const save = async (use: boolean) => {
    if (!res) return;
    const font = addMyFont(c, name, res.bytes, res.notes, res.file);
    if (!font) return;
    c.toast('success', t('lettering.wizard.saved', { name: font.name }));
    close();
    if (use && text) await applyFont(c, [text.id], `m:${font.id}`);
  };

  if (step === 'review' && res) {
    return (
      <div className="k-fn-section k-lt-wizard" data-step="review">
        <label className="k-field">
          <span className="k-field-label">{t('lettering.wizard.name')}</span>
          <input className="k-input" value={name} onChange={(e) => setName(e.target.value)} aria-label={t('lettering.wizard.name')} />
        </label>
        {res.notes.length > 0 && (
          <section className="k-lt-notes">
            <h3>{t('lettering.wizard.notes')}</h3>
            <ul>
              {res.notes.map((n, i) => (
                <li key={i}>{n}</li>
              ))}
            </ul>
          </section>
        )}
        <h3>{t('lettering.wizard.glyphs')}</h3>
        {!scratchAvailable(c) ? (
          <p className="k-field-hint">{t('lettering.wizard.noGrid')}</p>
        ) : (
          <div className="k-lt-glyph-grid" role="list" aria-label={t('lettering.wizard.glyphs')}>
            {(grid?.chars ?? GRID_CHARS.slice(0, 26)).map((ch) => (
              <div key={ch} className="k-lt-glyph" role="listitem" title={ch}>
                <OutlinePreview lines={grid ? (grid.glyphs.get(ch) ?? null) : undefined} height={34} title={ch} />
                <span>{ch}</span>
              </div>
            ))}
          </div>
        )}
        <p className="k-field-hint">{t('lettering.wizard.reviewHint')}</p>
        <div className="k-inline-actions k-lt-wizard-actions">
          <button type="button" className="k-btn ghost small" onClick={() => setStep('pick')}>
            <ArrowLeft size={14} aria-hidden /> {t('common.back')}
          </button>
          <button type="button" className={`k-btn small${text ? '' : ' primary'}`} disabled={!name.trim()} onClick={() => void save(false)}>
            {t('lettering.wizard.save')}
          </button>
          {text && (
            <button type="button" className="k-btn primary small" disabled={!name.trim()} onClick={() => void save(true)}>
              {t('lettering.wizard.saveUse')}
            </button>
          )}
        </div>
      </div>
    );
  }

  return (
    <div className="k-fn-section k-lt-wizard" data-step={step}>
      <p className="k-field-hint">{t('lettering.wizard.intro')}</p>
      <p className="k-banner info" role="note">
        {t('lettering.wizard.licence')}
      </p>
      <label className="k-check">
        <input type="checkbox" checked={agree} onChange={(e) => setAgree(e.target.checked)} /> {t('lettering.wizard.agree')}
      </label>
      {!canConvert && <p className="k-field-hint">{t('lettering.wizard.unavailable')}</p>}
      {error && (
        <p className="k-banner error" role="alert">
          {t('lettering.wizard.failed', { message: error })}
        </p>
      )}
      <div className="k-inline-actions k-lt-wizard-actions">
        <button type="button" className="k-btn ghost small" onClick={close}>
          {t('common.cancel')}
        </button>
        <button type="button" className="k-btn primary small" disabled={!agree || step === 'converting' || !canConvert} onClick={() => void pick()}>
          <FileType size={14} aria-hidden /> {step === 'converting' ? t('lettering.wizard.converting') : t('lettering.wizard.choose')}
        </button>
      </div>
      {myFonts.length > 0 && (
        <section className="k-lt-myfonts">
          <h3>{t('lettering.wizard.myFonts')}</h3>
          <ul>
            {myFonts.map((f) => (
              <li key={f.id}>
                <span>{f.name}</span>
                <span className="k-muted">
                  {f.source} · {formatInt(f.size / 1024, i18n.language)} KB
                </span>
                <button type="button" className="k-icon-btn small" aria-label={t('lettering.wizard.remove', { name: f.name })} title={t('lettering.wizard.remove', { name: f.name })} onClick={() => removeMyFont(c, f.id)}>
                  <Trash2 size={14} aria-hidden />
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  );
}
