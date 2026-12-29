// Print / PDF (OU-04 worksheet, OU-05 approval sheet, OU-07 + HO-06 true-size placement print with
// the hoop template grid, OU-06 company name / logo / default sections). One dialog, a live preview
// of the PDF the engine makes (refreshed as choices change), Save PDF and — where the browser can
// show PDFs — Open to print.

import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { BadgeCheck, Crosshair, Download, FileText, ImagePlus, LayoutGrid, LoaderCircle, Printer, Trash2 } from 'lucide-react';
import type { Design, ReportKind } from '@kasnak/engine-api';
import { GARMENTS } from '@kasnak/garments';
import { useApp, useController } from '../app/context';
import { Modal } from '../components/common/Modal';
import { Disclosure, Segmented, Select } from '../components/common/controls';
import { productName } from '../lib/preview';
import { isInch } from '../lib/units';
import { EMPTY_COLORWAYS, activeColorwayIndex, patternForColorway } from './colorways';
import { CheckRow } from './controls';
import { recordExport, savedToast, withBusy } from './exports';
import { renderAutoMockup } from './mockup';
import { buildReportRequest, makeReport, pickLogo, reportAvailable, reportFileName, saveReportSettings, setDefaultSection } from './reports';
import { REPORT_SECTIONS, type ReportSectionKey } from './state';

type MockupMode = 'preview' | 'auto' | 'none';

const KIND_ICONS: Record<ReportKind, typeof FileText> = {
  worksheet: FileText,
  approval: BadgeCheck,
  placement: Crosshair,
  // ui-decor (K5): the hooping order sheet (D-58)
  hoopings: LayoutGrid,
};

/**
 * ui-decor (K5): report kinds offered — the hooping order sheet only for designs with hoopings;
 * sections shown — the name list only with a roster, guides only with guide objects.
 */
export function reportKindsFor(design: Design | null): ReportKind[] {
  return (design?.hoopings?.length ?? 0) > 0 ? ['worksheet', 'approval', 'placement', 'hoopings'] : ['worksheet', 'approval', 'placement'];
}

export function shownSections(kind: ReportKind, design: Design | null): ReportSectionKey[] {
  const roster = (design?.roster?.rows.length ?? 0) > 0;
  const guides = !!design?.objects.some((o) => o.guide);
  return REPORT_SECTIONS[kind].filter((k) => (k !== 'roster' || roster) && (k !== 'guides' || guides));
}

export function ReportDialog({ initialKind, onClose }: { initialKind?: ReportKind; onClose: () => void }) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const lang = i18n.language.startsWith('tr') ? 'tr' : 'en';
  const settings = useApp((s) => s.production.report);
  const colorways = useApp((s) => s.design?.colorways ?? EMPTY_COLORWAYS);
  const revision = useApp((s) => s.doc.revision);
  const chosenMockup = useApp((s) => s.production.mockup);
  const designNotes = useApp((s) => s.design?.meta.notes ?? '');
  const lengthUnit = useApp((s) => s.lengthUnit);
  const design = useApp((s) => s.design); // ui-decor (K5): kinds and sections that apply
  const available = reportAvailable(c);

  const [kind, setKind] = useState<ReportKind>(initialKind ?? 'worksheet');
  const [colorway, setColorway] = useState<number | null>(() => activeColorwayIndex(c.store.getState()));
  const [customer, setCustomer] = useState('');
  const [notes, setNotes] = useState(designNotes);
  const [sections, setSections] = useState<Partial<Record<ReportSectionKey, boolean>>>(() => ({ ...settings.sections[initialKind ?? 'worksheet'] }));
  const [page, setPage] = useState<'a4' | 'letter'>(settings.page);
  const [units, setUnits] = useState<'mm' | 'inch'>(settings.units ?? (isInch(lengthUnit) ? 'inch' : 'mm'));
  const [mockupMode, setMockupMode] = useState<MockupMode>(chosenMockup ? 'preview' : 'auto');
  const [garmentId, setGarmentId] = useState(GARMENTS[0].id);
  const [company, setCompany] = useState(settings.company);
  const [busy, setBusy] = useState(false);
  const [previewUrl, setPreviewUrl] = useState<string | null>(null);
  const [previewing, setPreviewing] = useState(false);
  const [previewError, setPreviewError] = useState<string | null>(null);
  // Android has no viewer for PDFs inside a page: the frame would say "Web page not available".
  const showsPdf = navigator.pdfViewerEnabled !== false;
  const canPreview = available && showsPdf && typeof URL !== 'undefined' && typeof URL.createObjectURL === 'function';

  const chooseKind = (k: ReportKind) => {
    setKind(k);
    setSections({ ...c.store.getState().production.report.sections[k] });
  };

  // The approval sheet's mock-up, cached per colourway / garment / design revision.
  const mockCache = useRef<{ key: string; png: Uint8Array | null } | null>(null);
  const mockupBytes = async (): Promise<Uint8Array | null> => {
    if (kind !== 'approval' || mockupMode === 'none') return null;
    if (mockupMode === 'preview') return chosenMockup?.png ?? null;
    const key = `${colorway}|${garmentId}|${revision}`;
    if (mockCache.current?.key === key) return mockCache.current.png;
    const s = c.store.getState();
    const cw = colorway === null ? null : s.design?.colorways?.[colorway];
    const colour = cw?.fabric_color || s.design?.settings.fabric_color || undefined;
    const pattern = await patternForColorway(c, colorway);
    const m = await renderAutoMockup(c, { garmentId, colour: colour ?? undefined, pattern });
    mockCache.current = { key, png: m?.png ?? null };
    return m?.png ?? null;
  };

  const build = async () => buildReportRequest(c, { kind, colorway, customer, notes, sections, page, units, mockup: await mockupBytes() });

  // Live preview: the newest choices win; one engine call at a time.
  const gen = useRef(0);
  useEffect(() => {
    if (!canPreview) return;
    const my = ++gen.current;
    const timer = setTimeout(async () => {
      setPreviewing(true);
      try {
        const req = await build();
        const fn = c.engine.report!;
        const bytes = await c.run(() => fn.call(c.engine, req));
        if (my !== gen.current) return;
        const url = URL.createObjectURL(new Blob([bytes as BlobPart], { type: 'application/pdf' }));
        setPreviewUrl((old) => {
          if (old) URL.revokeObjectURL(old);
          return url;
        });
        setPreviewError(null);
      } catch (e) {
        if (my === gen.current) setPreviewError(e instanceof Error ? e.message : String(e));
      } finally {
        if (my === gen.current) setPreviewing(false);
      }
    }, 400);
    return () => clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [kind, colorway, customer, notes, sections, page, units, mockupMode, garmentId, revision, settings.company, settings.logo, canPreview]);
  useEffect(() => () => void (previewUrl && URL.revokeObjectURL(previewUrl)), [previewUrl]);

  const save = async () => {
    setBusy(true);
    try {
      const bytes = await withBusy(c, t('prod.report.making'), async () => makeReport(c, await build()));
      if (!bytes) return;
      const name = reportFileName(c, kind);
      const saved = await c.root.host.saveFile({ title: t('prod.report.title'), defaultName: name, filters: [{ name: 'PDF', extensions: ['pdf'] }], data: bytes }).catch(() => null);
      if (!saved) return;
      recordExport(c, { name: saved.name, path: saved.path, kind: 'report', format: 'pdf' });
      savedToast(c, saved.name, saved.path);
      onClose();
    } finally {
      setBusy(false);
    }
  };

  const openToPrint = () => {
    if (!previewUrl) return;
    window.open(previewUrl, '_blank', 'noopener');
  };

  const garmentOptions = useMemo(() => {
    const seen = new Set<string>();
    return GARMENTS.filter((g) => !seen.has(g.productId) && seen.add(g.productId)).map((g) => ({ value: g.id, label: productName(g.name[lang]) }));
  }, [lang]);

  return (
    <Modal
      open
      onClose={onClose}
      title={t('prod.report.title')}
      description={t('prod.report.description')}
      size="lg"
      className="k-prod-report-modal"
      locked={busy}
      footer={
        <>
          <button type="button" className="k-btn ghost" onClick={onClose}>
            {t('common.cancel')}
          </button>
          {canPreview && c.engine.platform === 'web' && (
            <button type="button" className="k-btn" disabled={!previewUrl || busy} onClick={openToPrint}>
              <Printer size={15} aria-hidden /> {t('prod.report.openToPrint')}
            </button>
          )}
          <button type="button" className="k-btn primary" disabled={!available || busy} aria-busy={busy} onClick={() => void save()}>
            {busy ? <LoaderCircle size={15} className="k-spin" aria-hidden /> : <Download size={15} aria-hidden />} {t('prod.report.save')}
          </button>
        </>
      }
    >
      <div className={`k-prod-report${showsPdf ? '' : ' no-preview'}`}>
        <div className="k-prod-report-side">
          {!available && <div className="k-banner warning">{t('prod.report.unavailable')}</div>}
          <div className="k-prod-kinds" role="radiogroup" aria-label={t('prod.report.kind')}>
            {reportKindsFor(design).map((k) => {
              const Icon = KIND_ICONS[k];
              return (
                <button key={k} type="button" role="radio" aria-checked={kind === k} className={`k-prod-kind${kind === k ? ' on' : ''}`} onClick={() => chooseKind(k)}>
                  <Icon size={18} aria-hidden />
                  <span className="k-prod-kind-name">{t(`prod.report.kinds.${k}`)}</span>
                  <span className="k-prod-kind-hint">{t(`prod.report.kindHints.${k}`)}</span>
                </button>
              );
            })}
          </div>
          {colorways.length > 0 && (
            <div className="k-field">
              <label className="k-field-label" htmlFor="k-report-colorway">
                {t('prod.cw.reportLabel')}
              </label>
              <Select
                id="k-report-colorway"
                ariaLabel={t('prod.cw.reportLabel')}
                value={colorway === null ? '' : String(colorway)}
                options={[{ value: '', label: t('prod.cw.main') }, ...colorways.map((cw, i) => ({ value: String(i), label: cw.name }))]}
                onChange={(v) => setColorway(v === '' ? null : Number(v))}
              />
            </div>
          )}
          {kind === 'approval' && (
            <>
              <div className="k-field">
                <label className="k-field-label" htmlFor="k-report-customer">
                  {t('prod.report.customer')}
                </label>
                <input id="k-report-customer" className="k-input" value={customer} maxLength={120} onChange={(e) => setCustomer(e.target.value)} />
              </div>
              <div className="k-field">
                <span className="k-field-label">{t('prod.report.mockup')}</span>
                <Segmented<MockupMode>
                  ariaLabel={t('prod.report.mockup')}
                  value={mockupMode}
                  options={[
                    ...(chosenMockup ? [{ value: 'preview' as const, label: t('prod.report.mockupPreview'), description: chosenMockup.label }] : []),
                    { value: 'auto' as const, label: t('prod.report.mockupAuto') },
                    { value: 'none' as const, label: t('prod.report.mockupNone') },
                  ]}
                  onChange={setMockupMode}
                />
                <div className="k-prod-mockup-row">
                  {mockupMode === 'auto' && (
                    <Select id="k-report-garment" ariaLabel={t('prod.report.garment')} value={garmentId} options={garmentOptions} onChange={setGarmentId} />
                  )}
                  <button type="button" className="k-link-btn" onClick={() => c.openDialog({ kind: 'finalLook', scene: 'garment' })}>
                    {t('prod.report.mockupChoose')}
                  </button>
                </div>
              </div>
            </>
          )}
          <div className="k-field">
            <label className="k-field-label" htmlFor="k-report-notes">
              {t('prod.report.notes')}
            </label>
            <textarea id="k-report-notes" className="k-input k-prod-notes" rows={3} value={notes} maxLength={2000} onChange={(e) => setNotes(e.target.value)} />
          </div>
          <fieldset className="k-prod-sections">
            <legend className="k-field-label">{t('prod.report.sections')}</legend>
            {shownSections(kind, design).map((k) => (
              <CheckRow key={k} label={t(`prod.report.section.${k}`)} checked={sections[k] !== false} onChange={(v) => setSections((s) => ({ ...s, [k]: v }))} />
            ))}
            <button
              type="button"
              className="k-link-btn"
              onClick={() => {
                for (const k of REPORT_SECTIONS[kind]) setDefaultSection(c, kind, k, sections[k] !== false);
                c.toast('success', t('prod.report.defaultsSaved'));
              }}
            >
              {t('prod.report.saveDefaults')}
            </button>
          </fieldset>
          <div className="k-prod-row2">
            <Segmented<'a4' | 'letter'>
              ariaLabel={t('prod.report.page')}
              value={page}
              options={[
                { value: 'a4', label: 'A4' },
                { value: 'letter', label: t('prod.report.letter') },
              ]}
              onChange={(v) => {
                setPage(v);
                saveReportSettings(c, { page: v });
              }}
            />
            <Segmented<'mm' | 'inch'>
              ariaLabel={t('prod.report.units')}
              value={units}
              options={[
                { value: 'mm', label: t('units.mm') },
                { value: 'inch', label: t('units.in') },
              ]}
              onChange={setUnits}
            />
          </div>
          {kind === 'placement' && <p className="k-field-hint">{t('prod.report.placementHint')}</p>}
          {/* ui-decor (K5) */}
          {kind === 'hoopings' && <p className="k-field-hint">{t('prod.report.hoopingsHint')}</p>}
          <Disclosure title={t('prod.report.company')} defaultOpen={!settings.company && !settings.logo && kind === 'approval'}>
            <div className="k-field">
              <label className="k-field-label" htmlFor="k-report-company">
                {t('prod.report.companyName')}
              </label>
              <input
                id="k-report-company"
                className="k-input"
                value={company}
                maxLength={120}
                onChange={(e) => setCompany(e.target.value)}
                onBlur={() => company !== settings.company && saveReportSettings(c, { company: company.trim() })}
              />
            </div>
            <div className="k-prod-logo">
              {settings.logo ? <img src={settings.logo} alt={t('prod.report.logo')} /> : <span className="k-muted">{t('prod.report.noLogo')}</span>}
              <button type="button" className="k-btn ghost small" onClick={() => void pickLogo(c)}>
                <ImagePlus size={14} aria-hidden /> {t(settings.logo ? 'prod.report.changeLogo' : 'prod.report.chooseLogo')}
              </button>
              {settings.logo && (
                <button type="button" className="k-icon-btn small" aria-label={t('prod.report.removeLogo')} title={t('prod.report.removeLogo')} onClick={() => saveReportSettings(c, { logo: null })}>
                  <Trash2 size={14} />
                </button>
              )}
            </div>
            <p className="k-field-hint">{t('prod.report.companyHint')}</p>
          </Disclosure>
        </div>
        {showsPdf && (
          <div className="k-prod-report-preview" aria-live="polite">
            {canPreview && previewUrl ? (
              <iframe className="k-prod-pdf" title={t('prod.report.preview')} src={`${previewUrl}#navpanes=0&view=FitH`} />
            ) : (
              <div className="k-prod-pdf-empty">
                {(() => {
                  const Icon = KIND_ICONS[kind];
                  return <Icon size={40} aria-hidden />;
                })()}
                <span>{previewError ? t('prod.report.failed', { message: previewError }) : canPreview ? t('prod.report.previewLoading') : t('prod.report.noPreview')}</span>
              </div>
            )}
            {previewing && previewUrl && (
              <span className="k-prod-pdf-busy">
                <LoaderCircle size={14} className="k-spin" aria-hidden /> {t('prod.report.updating')}
              </span>
            )}
          </div>
        )}
      </div>
    </Modal>
  );
}
