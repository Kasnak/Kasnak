// Image → embroidery (desktop) in the function panel (ui-fn (arrange/digitize); it used to be a modal
// dialog): pick an image, crop it, adjust brightness / contrast / sharpness, choose size / colours /
// detail / thread chart, watch the live colour-reduction preview, then auto-digitize; the new
// objects are selected for tweaking. The drawer sits over the canvas attached to the properties
// panel, so the canvas beside it stays usable; the picture and its compact preview fit the drawer's
// width, and "Make embroidery" stays at its bottom edge while the options scroll.
//
// Entry points (menus, palette, tool button, empty canvas, a dropped / pasted image, an EMB file's
// preview) call `openAutoDigitize(c, image?)`: an image passed in replaces the one on show, even
// when the function is already open.
//
// Wave K1 image track (ui-shell: AD-03 crop, AD-04 adjustments + live preview, AD-05 thread chart):
// `engine.previewColors` (optional, feature-detected) is called once as soon as an image is there
// (it warms the engine's cache: the first call is the slow one), then for every change through a
// latest-wins scheduler (one call in flight, at most one start per 60 ms); sliders never wait.
// Adjustments and the chart are remembered per user (imagePrefs); the crop belongs to the image.

import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ImagePlus, LoaderCircle, RotateCcw, Wand2 } from 'lucide-react';
import { createStore, type StoreApi } from 'zustand/vanilla';
import { useStore } from 'zustand';
import type { AutoDigitizeOptions, ColorPreview, ImageInfo } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { cmdLabel, fabricLabel } from '../../app/labels';
import { machineOptions } from '../../machines/machineList';
import type { Controller } from '../../store/controller';
import { useObjectUrl } from '../common/useObjectUrl';
import { Disclosure, FieldRow, NumberField, Segmented, Select, SwitchRow } from '../common/controls';
import { OutlineControls } from '../dialogs/OutlineControls';
import { ImageCropView } from '../dialogs/ImageCropView';
import type { DigitizePrefs } from '../../lib/digitizePrefs';
import { currentHoop } from '../../store/store';
import { errorMessage } from '../../lib/format';
import { closeFunctionPanel, openFunctionPanel } from '../../functions/functionPanel';
import { effectiveCrop, knownChart, PreviewScheduler, setImagePrefs, type CropRect } from '../../shell/imageTrack';

export const DIGITIZE_FN = 'digitize.image';

/** The picture to digitize: dropped, pasted, from an EMB preview or picked in the panel. */
export interface DigitizeImage {
  name: string;
  bytes: Uint8Array;
  /** The small preview stored in an EMB file (a note says details are lost). */
  fromEmb?: boolean;
}

interface DigitizeState {
  image: DigitizeImage | null;
}

const stores = new WeakMap<Controller, StoreApi<DigitizeState>>();

export function digitizeStore(c: Controller): StoreApi<DigitizeState> {
  let s = stores.get(c);
  if (!s) {
    s = createStore<DigitizeState>()(() => ({ image: null }));
    stores.set(c, s);
  }
  return s;
}

/** Show image → embroidery in the function panel; `image` (if given) is the picture to use. */
export function openAutoDigitize(c: Controller, image?: DigitizeImage): void {
  if (image) digitizeStore(c).setState({ image });
  openFunctionPanel(c, {
    id: DIGITIZE_FN,
    title: (t) => t('digitize.title'),
    icon: <Wand2 size={15} aria-hidden />,
    render: () => <AutoDigitizeBody />,
    // the next time starts without a picture (like the dialog did)
    onClose: () => digitizeStore(c).setState({ image: null }),
  });
}

type Adjust = { brightness: number; contrast: number; sharpen: number };

function AutoDigitizeBody() {
  const { t } = useTranslation();
  const c = useController();
  const hoop = useApp(currentHoop);
  const busy = useApp((s) => s.busy);
  const machines = useApp((s) => s.machines);
  const fabrics = useApp((s) => s.fabrics);
  const charts = useApp((s) => s.charts);
  const settings = useApp((s) => s.design?.settings);
  const image = useStore(digitizeStore(c), (s) => s.image);
  const setImage = (img: DigitizeImage) => digitizeStore(c).setState({ image: img });
  const [error, setError] = useState<string | null>(null);
  const [width, setWidth] = useState(() => Math.round(Math.min(100, (hoop?.width ?? 100) * 0.8)));
  // Portrait (faceless): a chest print sized by its height; the model ships with the desktop app.
  const [portraitHeight, setPortraitHeight] = useState(90);
  const portraitOk = c.engine.platform === 'desktop';
  // 0 = automatic (the engine picks up to 12); explicit values up to 32.
  const [colors, setColors] = useState(0);
  const [detail, setDetail] = useState(0.5);
  const [removeBg, setRemoveBg] = useState(true);
  // Style, line art and contour: the user's last choices (saved in the host settings).
  const prefs = useApp((s) => s.digitizePrefs);
  // Adjustments and chart: the user's last choices too (imagePrefs); live while a slider moves.
  const imagePrefs = useApp((s) => s.imagePrefs);
  const [adjust, setAdjust] = useState<Adjust>(() => ({ brightness: imagePrefs.brightness, contrast: imagePrefs.contrast, sharpen: imagePrefs.sharpen }));
  const chart = knownChart({ charts }, imagePrefs.thread_chart);
  const [minRegion, setMinRegion] = useState(2);
  const [info, setInfo] = useState<ImageInfo | null>(null);
  const [crop, setCrop] = useState<CropRect | null>(null);
  const [size, setSize] = useState<{ w: number; h: number } | null>(null);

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
        if (i.width_px > 0 && i.height_px > 0) setSize((cur) => cur ?? { w: i.width_px, h: i.height_px });
        // The suggestion is where the count starts when Automatic is turned off; Automatic stays
        // the default, as in `kasnak digitize`.
        if (i.suggested_colors > 0) setColors(Math.max(1, Math.min(32, Math.round(i.suggested_colors))));
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [image, c]);
  // A new picture: the crop starts over.
  useEffect(() => {
    setCrop(null);
    setSize(null);
  }, [image]);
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
  // ui-lettering (K4, AD-06): trace the outlines only, as guide objects (never stitched)
  const [outlinesOnly, setOutlinesOnly] = useState(false);

  /** Everything the engine needs, for the preview and for "Make embroidery". */
  const style = prefs.style === 'portrait' && !portraitOk ? 'auto' : prefs.style;
  const portrait = style === 'portrait';
  const options = useMemo<Partial<AutoDigitizeOptions>>(
    () => ({
      width_mm: width,
      ...(portrait ? { height_mm: portraitHeight, portrait_detail: prefs.portrait_detail } : {}),
      max_colors: autoColors ? 0 : Math.max(1, colors),
      // the portrait has its own level; the percentage (maybe set under another style) doesn't apply
      detail: portrait ? 0.5 : detail,
      remove_background: removeBg,
      min_region_mm2: minRegion,
      style,
      line_art: prefs.line_art,
      outlines: prefs.outlines,
      outline_color: prefs.outline_color,
      outline_style: prefs.outline_style,
      outline_width_mm: prefs.outline_width_mm,
      crop: size ? effectiveCrop(crop, size.w, size.h) : null,
      brightness: adjust.brightness,
      contrast: adjust.contrast,
      sharpen: adjust.sharpen,
      thread_chart: chart,
      ...(outlinesOnly ? { outlines_only: true } : {}), // ui-lettering (K4, AD-06)
    }),
    [width, style, portrait, portraitHeight, autoColors, colors, detail, removeBg, minRegion, prefs, crop, size, adjust, chart, outlinesOnly],
  );

  // ----- live colour preview (AD-04) -----
  const canPreview = typeof c.engine.previewColors === 'function';
  const [preview, setPreview] = useState<{ data: ColorPreview; ms: number } | null>(null);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const [previewBusy, setPreviewBusy] = useState(false);
  const [view, setView] = useState<'preview' | 'original'>(canPreview ? 'preview' : 'original');
  const schedulerRef = useRef<PreviewScheduler<{ bytes: Uint8Array; o: Partial<AutoDigitizeOptions> }, ColorPreview> | null>(null);
  const engine = c.engine;
  useEffect(() => {
    if (!canPreview) return;
    const s = new PreviewScheduler<{ bytes: Uint8Array; o: Partial<AutoDigitizeOptions> }, ColorPreview>(
      ({ bytes, o }) => {
        setPreviewBusy(true);
        return engine.previewColors!(bytes, o);
      },
      (data, ms) => {
        setPreviewBusy(false);
        setPreviewError(null);
        setPreview({ data, ms });
      },
      (e) => {
        setPreviewBusy(false);
        setPreviewError(errorMessage(e));
      },
      60,
    );
    schedulerRef.current = s;
    return () => {
      s.dispose();
      schedulerRef.current = null;
    };
  }, [canPreview, engine]);
  // A new picture: no stale preview; the first request (warm-up) starts at once.
  useEffect(() => {
    setPreview(null);
    setPreviewError(null);
  }, [image]);
  useEffect(() => {
    if (image) schedulerRef.current?.request({ bytes: image.bytes, o: options });
  }, [image, options]);
  const previewUrl = useObjectUrl(preview?.data.png, 'image/png');

  const close = () => closeFunctionPanel(c, DIGITIZE_FN);
  const run = async () => {
    if (!image) return;
    if (machineChoice && settings && machineChoice !== settings.machine) await c.setMachine(machineChoice);
    if (fabricChoice && settings && fabricChoice !== settings.fabric) await c.setSettings({ fabric: fabricChoice }, cmdLabel('cmd.fabric'));
    const ok = await c.autoDigitize(image.bytes, options as AutoDigitizeOptions, image.name);
    if (ok) close();
  };

  const adjustField = (key: keyof Adjust, min: number) => (
    <NumberField
      key={key}
      label={t(`shell.image.${key}`)}
      value={Math.round(adjust[key] * 100)}
      min={min}
      max={100}
      step={5}
      decimals={0}
      unit="%"
      slider
      onPreview={(v) => setAdjust((a) => ({ ...a, [key]: v / 100 }))}
      onCommit={(v) => {
        setAdjust((a) => ({ ...a, [key]: v / 100 }));
        setImagePrefs(c, { [key]: v / 100 });
      }}
    />
  );
  const adjusted = adjust.brightness !== 0 || adjust.contrast !== 0 || adjust.sharpen !== 0;
  const showPreview = canPreview && view === 'preview' && !!previewUrl;
  const cropText = size && crop ? t('shell.image.cropSize', { w: Math.round(crop.width), h: Math.round(crop.height) }) : null;

  return (
    <div className="k-digitize-fn" aria-busy={!!busy}>
      <div className="k-fn-section k-digitize-preview">
        {image && url ? (
          <>
            {canPreview && (
              <Segmented<'preview' | 'original'>
                ariaLabel={t('shell.image.view')}
                value={view}
                options={[
                  { value: 'preview', label: t('shell.image.preview') },
                  { value: 'original', label: `${t('shell.image.original')} · ${t('shell.image.crop')}` },
                ]}
                onChange={setView}
              />
            )}
            <div className="k-digitize-stage" aria-busy={previewBusy}>
              {showPreview ? (
                <img className="k-digitize-reduced" src={previewUrl!} alt={t('shell.image.preview')} data-preview-ms={preview ? Math.round(preview.ms) : undefined} />
              ) : (
                <ImageCropView
                  url={url}
                  alt={image.name}
                  size={size}
                  crop={crop}
                  onCrop={setCrop}
                  onSize={(s) => {
                    // The decoded picture's own size wins over the analysis; a crop made on another size starts over.
                    if (size && (size.w !== s.w || size.h !== s.h)) setCrop(null);
                    setSize(s);
                  }}
                />
              )}
              {canPreview && previewBusy && (
                <span className="k-digitize-updating" role="status">
                  <LoaderCircle size={13} className="k-spin" aria-hidden /> {t('shell.image.previewing')}
                </span>
              )}
            </div>
            {!showPreview && (
              <div className="k-digitize-crop-row">
                <span className="k-muted">{cropText ?? t('shell.image.cropHint')}</span>
                {crop && (
                  <button type="button" className="k-btn ghost small" onClick={() => setCrop(null)}>
                    {t('shell.image.cropReset')}
                  </button>
                )}
              </div>
            )}
            {previewError && <p className="k-banner warning">{t('shell.image.previewFailed', { message: previewError })}</p>}
            {preview && preview.data.palette.length > 0 && (
              <div className="k-digitize-palette" aria-label={t('shell.image.colours', { count: preview.data.palette.length })}>
                <span className="k-muted">{t('shell.image.colours', { count: preview.data.palette.length })}</span>
                <ul>
                  {preview.data.palette.map((col, i) => (
                    <li key={`${col}-${i}`} title={col}>
                      <span className="k-swatch small" style={{ background: col }} />
                      {preview.data.thread_names[i] && <span className="k-digitize-thread">{preview.data.thread_names[i]}</span>}
                    </li>
                  ))}
                </ul>
              </div>
            )}
          </>
        ) : (
          <>
            <p className="k-field-hint">{t('digitize.description')}</p>
            <button type="button" className="k-dropzone" data-lesson="digitize-pick" onClick={() => void pick()}>
              <ImagePlus size={26} aria-hidden />
              <span>{t('digitize.pick')}</span>
              <span className="k-muted">{t('digitize.formats')}</span>
            </button>
          </>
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
            {portrait
              ? preview && preview.data.height_px > 0 && (
                  <div>
                    {t('digitize.size', { w: Math.round((portraitHeight * preview.data.width_px) / preview.data.height_px), h: portraitHeight })}
                  </div>
                )
              : heightMm !== null && <div>{t('digitize.size', { w: width, h: Math.round(heightMm) })}</div>}
            {info.palette.length > 0 && !preview && (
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
      <div className="k-fn-section k-digitize-options">
        <div className="k-field">
          <span className="k-field-label">{t('digitize.style')}</span>
          <Segmented<DigitizePrefs['style']>
            ariaLabel={t('digitize.style')}
            value={style}
            options={(['auto', 'logo', 'illustration', 'photo', 'portrait'] as const)
              .filter((v) => portraitOk || v !== 'portrait')
              .map((v) => ({ value: v, label: t(`digitize.styles.${v}`) }))}
            onChange={(v) => c.setDigitizePrefs({ style: v })}
          />
          <div className="k-field-hint">{t(`digitize.styleHints.${style}`)}</div>
          {!portraitOk && <div className="k-field-hint">{t('digitize.portraitDesktop')}</div>}
        </div>
        {portrait ? (
          <>
            <NumberField
              label={t('digitize.height')}
              hint={hoop ? t('digitize.widthHint', { w: hoop.width, h: hoop.height }) : undefined}
              value={portraitHeight}
              min={20}
              max={Math.max(50, hoop?.height ?? 400)}
              step={1}
              decimals={0}
              unit={t('units.mm')}
              slider
              onCommit={setPortraitHeight}
            />
            {/* right under the style, so the preview stays in view while the level changes */}
            <NumberField
              label={t('digitize.portraitDetail')}
              value={prefs.portrait_detail}
              min={1}
              max={5}
              step={1}
              decimals={0}
              slider
              onCommit={(v) => c.setDigitizePrefs({ portrait_detail: Math.round(v) })}
            />
            <div className="k-digitize-ends" aria-hidden>
              <span>{t('digitize.portraitDetailLess')}</span>
              <span>{t('digitize.portraitDetailMore')}</span>
            </div>
            <p className="k-field-hint">{t('digitize.portraitDetailHint')}</p>
          </>
        ) : (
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
        )}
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
            onPreview={(v) => setColors(Math.max(1, Math.round(v)))}
            onCommit={(v) => setColors(Math.max(1, Math.round(v)))}
          />
        )}
        {/* AD-05: match the colours to a thread chart (the machine file names them the same) */}
        <FieldRow label={t('shell.image.chart')} htmlFor="k-digitize-chart">
          <Select<string>
            id="k-digitize-chart"
            ariaLabel={t('shell.image.chart')}
            value={chart ?? ''}
            options={[{ value: '', label: t('shell.image.chartImage') }, ...charts.map((ch) => ({ value: ch.id, label: ch.name }))]}
            onChange={(v) => setImagePrefs(c, { thread_chart: v || null })}
          />
        </FieldRow>
        {chart && <p className="k-field-hint">{t('shell.image.chartHint')}</p>}
        {/* AD-04: picture adjustments, live in the preview */}
        <div className="k-digitize-adjust" role="group" aria-label={t('shell.image.adjust')}>
          <div className="k-digitize-adjust-head">
            <span className="k-field-label">{t('shell.image.adjust')}</span>
            {adjusted && (
              <button
                type="button"
                className="k-btn ghost small"
                onClick={() => {
                  setAdjust({ brightness: 0, contrast: 0, sharpen: 0 });
                  setImagePrefs(c, { brightness: 0, contrast: 0, sharpen: 0 });
                }}
              >
                <RotateCcw size={13} aria-hidden /> {t('shell.image.resetAdjust')}
              </button>
            )}
          </div>
          {adjustField('brightness', -100)}
          {adjustField('contrast', -100)}
          {adjustField('sharpen', 0)}
          <p className="k-field-hint">{t('shell.image.adjustHint')}</p>
        </div>
        {!portrait && (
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
        )}
        {/* the portrait always drops the background and makes its own detail lines */}
        {!portrait && <SwitchRow label={t('digitize.removeBg')} checked={removeBg} onChange={setRemoveBg} />}
        {!portrait && info?.background && (
          <div className={removeBg ? 'k-bg-note' : 'k-bg-note off'}>
            <span className="k-swatch small" style={{ background: info.background }} title={info.background} />
            <span>{removeBg ? t('digitize.bgRemoved', { color: info.background.toUpperCase() }) : t('digitize.bgKept', { color: info.background.toUpperCase() })}</span>
          </div>
        )}
        {!portrait && (
          <>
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
          </>
        )}
        <SwitchRow label={t('digitize.outlines')} hint={t('digitize.outlinesHint')} checked={prefs.outlines} onChange={(v) => c.setDigitizePrefs({ outlines: v })} />
        {prefs.outlines && <OutlineControls />}
        {/* ui-lettering (K4, AD-06) */}
        <SwitchRow label={t('lettering.digitize.outlinesOnly')} hint={t('lettering.digitize.outlinesOnlyHint')} checked={outlinesOnly} onChange={setOutlinesOnly} />
        {settings && (
          <>
            <FieldRow label={t('machine.machine')}>
              <Select
                ariaLabel={t('machine.machine')}
                value={machineChoice ?? settings.machine}
                options={machineOptions(t, machines)}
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
      {/* stays at the drawer's bottom edge while the options scroll */}
      <div className="k-inline-actions k-digitize-fn-actions">
        <button type="button" className="k-btn ghost small" onClick={close} disabled={!!busy}>
          {t('common.cancel')}
        </button>
        <button type="button" className="k-btn primary small" data-lesson="digitize-make" disabled={!image || !!busy} onClick={() => void run()}>
          {busy ? <LoaderCircle size={14} className="k-spin" aria-hidden /> : <Wand2 size={14} aria-hidden />}
          {busy ? t('busy.digitizing') : t('digitize.make')}
        </button>
      </div>
    </div>
  );
}
