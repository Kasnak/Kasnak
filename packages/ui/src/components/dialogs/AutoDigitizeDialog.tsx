// Image → embroidery (desktop): pick an image, choose size / colors / detail, auto-digitize,
// then the new objects are selected for tweaking.

import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ImagePlus, LoaderCircle, Wand2 } from 'lucide-react';
import type { ImageInfo } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { cmdLabel, fabricLabel, machineLabel } from '../../app/labels';
import { Modal } from '../common/Modal';
import { useObjectUrl } from '../common/useObjectUrl';
import { Disclosure, FieldRow, NumberField, Segmented, Select, SwitchRow } from '../common/controls';
import { OutlineControls } from './OutlineControls';
import type { DigitizePrefs } from '../../lib/digitizePrefs';
import { currentHoop } from '../../store/store';
import { errorMessage } from '../../lib/format';

export function AutoDigitizeDialog({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const c = useController();
  const hoop = useApp(currentHoop);
  const busy = useApp((s) => s.busy);
  const machines = useApp((s) => s.machines);
  const fabrics = useApp((s) => s.fabrics);
  const settings = useApp((s) => s.design?.settings);
  const [image, setImage] = useState<{ name: string; bytes: Uint8Array; fromEmb?: boolean } | null>(() => {
    const p = c.pendingImage;
    c.pendingImage = null;
    return p;
  });
  const [error, setError] = useState<string | null>(null);
  const [width, setWidth] = useState(() => Math.round(Math.min(100, (hoop?.width ?? 100) * 0.8)));
  // 0 = automatic (the engine picks up to 12); explicit values up to 32.
  const [colors, setColors] = useState(0);
  const [detail, setDetail] = useState(0.5);
  const [removeBg, setRemoveBg] = useState(true);
  // Style, line art and contour: the user's last choices (saved in the host settings).
  const prefs = useApp((s) => s.digitizePrefs);
  const [minRegion, setMinRegion] = useState(2);
  const [info, setInfo] = useState<ImageInfo | null>(null);

  // Optional engine analysis: suggested colour count, main colours, background, proportions.
  useEffect(() => {
    setInfo(null);
    const analyze = c.engine.analyzeImage;
    if (!image || !analyze) return;
    let alive = true;
    analyze
      .call(c.engine, image.bytes)
      .then((i) => {
        if (!alive) return;
        setInfo(i);
        if (i.suggested_colors > 0) {
          setColors(Math.max(1, Math.min(32, Math.round(i.suggested_colors))));
          setAutoColors(false);
        }
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [image, c]);
  const heightMm = info && info.content_width_px > 0 ? (width * info.content_height_px) / info.content_width_px : null;

  const ext = image?.name.split('.').pop()?.toLowerCase();
  const url = useObjectUrl(
    image?.bytes,
    ext === 'jpg' || ext === 'jpeg' ? 'image/jpeg' : ext === 'webp' ? 'image/webp' : ext === 'bmp' ? 'image/bmp' : 'image/png',
  );

  const pick = async () => {
    setError(null);
    try {
      const f = await c.engine.host.openFile({
        title: t('digitize.pick'),
        filters: [{ name: t('files.images'), extensions: ['png', 'jpg', 'jpeg', 'webp', 'bmp'] }],
      });
      if (f) setImage({ name: f.name, bytes: f.bytes });
    } catch (e) {
      setError(errorMessage(e));
    }
  };

  // Machine and fabric are chosen here and applied only on "Make embroidery" (UX F31).
  const [machineChoice, setMachineChoice] = useState<string | null>(null);
  const [fabricChoice, setFabricChoice] = useState<string | null>(null);
  const [autoColors, setAutoColors] = useState(true);

  const run = async () => {
    if (!image) return;
    if (machineChoice && settings && machineChoice !== settings.machine) await c.setMachine(machineChoice);
    if (fabricChoice && settings && fabricChoice !== settings.fabric) await c.setSettings({ fabric: fabricChoice }, cmdLabel('cmd.fabric'));
    const ok = await c.autoDigitize(
      image.bytes,
      {
        width_mm: width,
        max_colors: autoColors ? 0 : Math.max(1, colors),
        detail,
        remove_background: removeBg,
        min_region_mm2: minRegion,
        style: prefs.style,
        line_art: prefs.line_art,
        outlines: prefs.outlines,
        outline_color: prefs.outline_color,
        outline_style: prefs.outline_style,
        outline_width_mm: prefs.outline_width_mm,
      },
      image.name,
    );
    if (ok) onClose();
  };

  return (
    <Modal
      open
      onClose={onClose}
      title={t('digitize.title')}
      description={t('digitize.description')}
      size="lg"
      locked={!!busy}
      footer={
        <>
          <button type="button" className="k-btn ghost" onClick={onClose} disabled={!!busy}>
            {t('common.cancel')}
          </button>
          <button type="button" className="k-btn primary" disabled={!image || !!busy} onClick={() => void run()}>
            {busy ? <LoaderCircle size={15} className="k-spin" aria-hidden /> : <Wand2 size={15} aria-hidden />}
            {busy ? t('busy.digitizing') : t('digitize.make')}
          </button>
        </>
      }
    >
      <div className="k-digitize">
        <div className="k-digitize-preview">
          {image && url ? (
            <img src={url} alt={image.name} />
          ) : (
            <button type="button" className="k-dropzone" onClick={() => void pick()}>
              <ImagePlus size={28} aria-hidden />
              <span>{t('digitize.pick')}</span>
              <span className="k-muted">{t('digitize.formats')}</span>
            </button>
          )}
          {image && (
            <div className="k-digitize-file">
              <span title={image.name}>{image.name}</span>
              <button type="button" className="k-btn ghost small" onClick={() => void pick()} disabled={!!busy}>
                {t('digitize.change')}
              </button>
            </div>
          )}
          {image?.fromEmb && <p className="k-note k-digitize-emb-note">{t('digitize.embNote')}</p>}
          {info && (
            <div className="k-digitize-info">
              {heightMm !== null && <div>{t('digitize.size', { w: width, h: Math.round(heightMm) })}</div>}
              {info.palette.length > 0 && (
                <div className="k-digitize-colors" aria-label={t('digitize.detected')}>
                  <span className="k-muted">{t('digitize.detected')}</span>
                  {info.palette.slice(0, 12).map((col) => (
                    <span key={col} className="k-swatch small" style={{ background: col }} title={col} />
                  ))}
                </div>
              )}
            </div>
          )}
          {error && <p className="k-banner error">{error}</p>}
        </div>
        <div className="k-digitize-options">
          <div className="k-field">
            <span className="k-field-label">{t('digitize.style')}</span>
            <Segmented<DigitizePrefs['style']>
              ariaLabel={t('digitize.style')}
              value={prefs.style}
              options={(['auto', 'logo', 'illustration', 'photo'] as const).map((v) => ({ value: v, label: t(`digitize.styles.${v}`) }))}
              onChange={(v) => c.setDigitizePrefs({ style: v })}
            />
            <div className="k-field-hint">{t(`digitize.styleHints.${prefs.style}`)}</div>
          </div>
          <NumberField
            label={t('digitize.width')}
            hint={hoop ? t('digitize.widthHint', { w: hoop.width, h: hoop.height }) : undefined}
            value={width}
            min={10}
            max={Math.max(50, hoop?.width ?? 400)}
            step={1}
            decimals={0}
            unit={t('units.mm')}
            slider
            onCommit={setWidth}
          />
          {/* UX F31: an explicit "Automatic" switch instead of "0 = automatic" */}
          <SwitchRow label={t('digitize.colorsAutoSwitch')} hint={autoColors ? t('digitize.colorsAuto') : undefined} checked={autoColors} onChange={setAutoColors} />
          {!autoColors && (
            <NumberField
              label={t('digitize.colors')}
              value={Math.max(1, colors)}
              min={1}
              max={32}
              step={1}
              decimals={0}
              slider
              onCommit={(v) => setColors(Math.max(1, Math.round(v)))}
            />
          )}
          <NumberField
            label={t('digitize.detail')}
            hint={t('digitize.detailHint')}
            value={Math.round(detail * 100)}
            min={0}
            max={100}
            step={5}
            decimals={0}
            unit="%"
            slider
            onCommit={(v) => setDetail(v / 100)}
          />
          <SwitchRow label={t('digitize.removeBg')} checked={removeBg} onChange={setRemoveBg} />
          {info?.background && (
            <div className={removeBg ? 'k-bg-note' : 'k-bg-note off'}>
              <span className="k-swatch small" style={{ background: info.background }} title={info.background} />
              <span>{removeBg ? t('digitize.bgRemoved', { color: info.background.toUpperCase() }) : t('digitize.bgKept', { color: info.background.toUpperCase() })}</span>
            </div>
          )}
          <FieldRow label={t('digitize.lineArt')} htmlFor="k-line-art">
            <Select<DigitizePrefs['line_art']>
              id="k-line-art"
              ariaLabel={t('digitize.lineArt')}
              value={prefs.line_art}
              options={(['auto', 'on', 'off'] as const).map((v) => ({ value: v, label: t(`digitize.lineArtOptions.${v}`) }))}
              onChange={(v) => c.setDigitizePrefs({ line_art: v })}
            />
          </FieldRow>
          <p className="k-field-hint">{t('digitize.lineArtHint')}</p>
          <SwitchRow label={t('digitize.outlines')} hint={t('digitize.outlinesHint')} checked={prefs.outlines} onChange={(v) => c.setDigitizePrefs({ outlines: v })} />
          {prefs.outlines && <OutlineControls />}
          {settings && (
            <>
              <FieldRow label={t('machine.machine')}>
                <Select
                  ariaLabel={t('machine.machine')}
                  value={machineChoice ?? settings.machine}
                  options={machines.map((m) => ({ value: m.id, label: machineLabel(t, m) }))}
                  onChange={setMachineChoice}
                />
              </FieldRow>
              <FieldRow label={t('fabric.fabric')}>
                <Select
                  ariaLabel={t('fabric.fabric')}
                  value={fabricChoice ?? settings.fabric}
                  options={fabrics.map((f) => ({ value: f.id, label: fabricLabel(t, f).name }))}
                  onChange={setFabricChoice}
                />
              </FieldRow>
            </>
          )}
          <Disclosure title={t('props.advanced')}>
            <NumberField
              label={t('digitize.minRegion')}
              hint={t('digitize.minRegionHint')}
              value={minRegion}
              min={0.5}
              max={20}
              step={0.5}
              decimals={1}
              unit={t('units.mm2')}
              onCommit={setMinRegion}
            />
          </Disclosure>
        </div>
      </div>
    </Modal>
  );
}
