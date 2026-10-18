// Export outlines / stitch lines / appliqué cut pieces as SVG or DXF (OU-11, AP-05), mirrored for
// cutting from the back of the fabric when needed. A live SVG preview shows exactly what is written.

import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Download, LoaderCircle } from 'lucide-react';
import type { VectorExportOptions } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { Modal } from '../components/common/Modal';
import { Segmented, Select, TileChoice } from '../components/common/controls';
import { EMPTY_COLORWAYS, activeColorwayIndex } from './colorways';
import { ToggleRow } from './controls';
import { exportVectorFile, hasApplique, vectorAvailable, vectorBytes, vectorFileName } from './vector';

type Content = VectorExportOptions['content'];

function ContentIcon({ kind }: { kind: Content }) {
  // Original line pictures: an outline, zig-zag stitch lines, a cut piece with scissors marks.
  if (kind === 'outlines') return (
    <svg viewBox="0 0 32 24" width="32" height="24" aria-hidden>
      <path d="M6 18 C6 6 26 6 26 14 C26 20 14 21 6 18 Z" fill="none" stroke="currentColor" strokeWidth="1.6" />
    </svg>
  );
  if (kind === 'stitches') return (
    <svg viewBox="0 0 32 24" width="32" height="24" aria-hidden>
      <path d="M4 18 L8 6 L12 18 L16 6 L20 18 L24 6 L28 18" fill="none" stroke="currentColor" strokeWidth="1.4" />
    </svg>
  );
  return (
    <svg viewBox="0 0 32 24" width="32" height="24" aria-hidden>
      <path d="M8 19 L16 4 L24 19 Z" fill="none" stroke="currentColor" strokeWidth="1.6" strokeDasharray="3 2" />
      <circle cx="26" cy="7" r="2" fill="none" stroke="currentColor" strokeWidth="1.2" />
      <circle cx="26" cy="13" r="2" fill="none" stroke="currentColor" strokeWidth="1.2" />
    </svg>
  );
}

export function VectorExportDialog({ initialContent, onClose }: { initialContent?: Content; onClose: () => void }) {
  const { t } = useTranslation();
  const c = useController();
  const design = useApp((s) => s.design);
  const revision = useApp((s) => s.doc.revision);
  const colorways = useApp((s) => s.design?.colorways ?? EMPTY_COLORWAYS);
  const applique = hasApplique(design);
  const available = vectorAvailable(c);
  const [content, setContent] = useState<Content>(initialContent === 'applique_pieces' && !applique ? 'outlines' : (initialContent ?? (applique ? 'applique_pieces' : 'outlines')));
  const [format, setFormat] = useState<'svg' | 'dxf'>(content === 'applique_pieces' ? 'dxf' : 'svg');
  const [mirror, setMirror] = useState(false);
  const [colorway, setColorway] = useState<number | null>(() => activeColorwayIndex(c.store.getState()));
  const [busy, setBusy] = useState(false);
  const [preview, setPreview] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const opts: VectorExportOptions = { format, content, mirror, ...(content === 'stitches' ? { colorway } : {}) };

  // Live preview (always SVG, whatever is written).
  const gen = useRef(0);
  useEffect(() => {
    if (!available) return;
    const my = ++gen.current;
    const timer = setTimeout(async () => {
      try {
        const bytes = await vectorBytes(c, { ...opts, format: 'svg' });
        if (my !== gen.current) return;
        const text = new TextDecoder().decode(bytes);
        setPreview(`data:image/svg+xml;charset=utf-8,${encodeURIComponent(text)}`);
        setError(null);
      } catch (e) {
        if (my === gen.current) {
          setPreview(null);
          setError(e instanceof Error ? e.message : String(e));
        }
      }
    }, 150);
    return () => clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [content, mirror, colorway, revision, available]);

  const save = async () => {
    setBusy(true);
    try {
      if (await exportVectorFile(c, opts)) onClose();
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      open
      onClose={onClose}
      title={t('prod.vector.title')}
      description={t('prod.vector.description')}
      size="lg"
      locked={busy}
      footer={
        <>
          <button type="button" className="k-btn ghost" onClick={onClose}>
            {t('common.cancel')}
          </button>
          <button type="button" className="k-btn primary" disabled={!available || busy} onClick={() => void save()}>
            {busy ? <LoaderCircle size={15} className="k-spin" aria-hidden /> : <Download size={15} aria-hidden />} {t('prod.vector.save', { ext: format.toUpperCase() })}
          </button>
        </>
      }
    >
      <div className="k-prod-vector">
        <div className="k-prod-vector-side">
          {!available && <div className="k-banner warning">{t('prod.vector.unavailable')}</div>}
          <TileChoice<Content>
            ariaLabel={t('prod.vector.content')}
            value={content}
            options={[
              { value: 'outlines', label: t('prod.vector.contents.outlines'), description: t('prod.vector.contentHints.outlines'), icon: <ContentIcon kind="outlines" /> },
              { value: 'stitches', label: t('prod.vector.contents.stitches'), description: t('prod.vector.contentHints.stitches'), icon: <ContentIcon kind="stitches" /> },
              {
                value: 'applique_pieces',
                label: t('prod.vector.contents.applique_pieces'),
                description: applique ? t('prod.vector.contentHints.applique_pieces') : t('prod.vector.noApplique'),
                icon: <ContentIcon kind="applique_pieces" />,
                disabled: !applique,
              },
            ]}
            onChange={(v) => {
              setContent(v);
              if (v === 'applique_pieces') setFormat('dxf');
            }}
          />
          <div className="k-field">
            <span className="k-field-label">{t('prod.vector.format')}</span>
            <Segmented<'svg' | 'dxf'>
              ariaLabel={t('prod.vector.format')}
              value={format}
              options={[
                { value: 'svg', label: 'SVG', description: t('prod.vector.svgHint') },
                { value: 'dxf', label: 'DXF', description: t('prod.vector.dxfHint') },
              ]}
              onChange={setFormat}
            />
          </div>
          <ToggleRow label={t('prod.vector.mirror')} hint={t('prod.vector.mirrorHint')} checked={mirror} onChange={setMirror} />
          {content === 'stitches' && colorways.length > 0 && (
            <div className="k-field">
              <label className="k-field-label" htmlFor="k-vector-colorway">
                {t('prod.cw.exportLabel')}
              </label>
              <Select
                id="k-vector-colorway"
                ariaLabel={t('prod.cw.exportLabel')}
                value={colorway === null ? '' : String(colorway)}
                options={[{ value: '', label: t('prod.cw.main') }, ...colorways.map((cw, i) => ({ value: String(i), label: cw.name }))]}
                onChange={(v) => setColorway(v === '' ? null : Number(v))}
              />
            </div>
          )}
          <p className="k-field-hint">{t('prod.vector.fileName', { name: vectorFileName(c, opts) })}</p>
        </div>
        <div className="k-prod-vector-preview">
          {preview ? <img src={preview} alt={t('prod.vector.preview')} /> : <span className="k-muted">{error ? t('prod.vector.previewFailed', { message: error }) : t('prod.vector.previewLoading')}</span>}
          {mirror && preview && <span className="k-prod-badge">{t('prod.vector.mirrored')}</span>}
        </div>
      </div>
    </Modal>
  );
}
