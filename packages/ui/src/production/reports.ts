// Printable reports (OU-04 worksheet, OU-05 approval sheet, OU-06 report settings, OU-07 / HO-06
// true-size placement print with the hoop template grid). The PDF is made by the engine
// (`engine.report`, D-50 — optional, feature-detected); the UI gathers the request: kind,
// colourway, page and units, the user's company name and logo, customer, notes, sections and, for
// approval sheets, the product mock-up (D-37).

import type { ReportKind, ReportRequest } from '@kasnak/engine-api';
import { errorMessage, safeFileStem } from '../lib/format';
import { isInch } from '../lib/units';
import type { Controller } from '../store/controller';
import { suggestedStem } from '../store/store';
import { PROD_SETTINGS, REPORT_SECTIONS, type ReportSectionKey, type ReportSettings } from './state';

export const REPORT_KINDS: ReportKind[] = ['worksheet', 'approval', 'placement'];

export function reportAvailable(c: Controller): boolean {
  return typeof c.engine.report === 'function';
}

export interface ReportChoice {
  kind: ReportKind;
  colorway: number | null;
  customer?: string;
  notes?: string;
  /** Sections for this report (missing = the saved defaults of the kind). */
  sections?: Partial<Record<ReportSectionKey, boolean>>;
  page?: 'a4' | 'letter';
  units?: 'mm' | 'inch';
  mockup?: Uint8Array | null;
}

/** data: URL → bytes (null for anything else). */
export function dataUrlBytes(url: string | null): Uint8Array | null {
  if (!url) return null;
  const m = /^data:image\/(png|jpeg);base64,(.+)$/.exec(url);
  if (!m) return null;
  try {
    return Uint8Array.from(atob(m[2]), (ch) => ch.charCodeAt(0));
  } catch {
    return null;
  }
}

export function bytesToDataUrl(bytes: Uint8Array, mime: 'image/png' | 'image/jpeg'): string {
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return `data:${mime};base64,${btoa(s)}`;
}

/** The request for `engine.report`: the user's report settings + this report's choices. */
export function buildReportRequest(c: Controller, choice: ReportChoice): ReportRequest {
  const s = c.store.getState();
  const settings = s.production.report;
  const sections = { ...settings.sections[choice.kind], ...(choice.sections ?? {}) };
  const units = choice.units ?? settings.units ?? (isInch(s.lengthUnit) ? 'inch' : 'mm');
  const req: ReportRequest = {
    kind: choice.kind,
    colorway: choice.colorway,
    page: choice.page ?? settings.page,
    units,
    language: s.language === 'tr' ? 'tr' : 'en',
    sections: Object.fromEntries(REPORT_SECTIONS[choice.kind].map((k) => [k, sections[k] !== false])),
  };
  if (settings.company.trim()) req.company = settings.company.trim();
  const logo = dataUrlBytes(settings.logo);
  if (logo) req.logo = logo;
  if (choice.customer?.trim()) req.customer = choice.customer.trim();
  const notes = choice.notes ?? s.design?.meta.notes ?? '';
  if (notes.trim()) req.notes = notes.trim();
  if (choice.kind === 'approval' && choice.mockup) req.mockup_png = choice.mockup;
  return req;
}

export async function makeReport(c: Controller, req: ReportRequest): Promise<Uint8Array | null> {
  const report = c.engine.report;
  if (!report) {
    c.toast('warning', c.t('prod.report.unavailable'));
    return null;
  }
  try {
    return await c.run(() => report.call(c.engine, req));
  } catch (e) {
    c.toast('error', c.t('prod.report.failed', { message: errorMessage(e) }));
    return null;
  }
}

export function reportFileName(c: Controller, kind: ReportKind): string {
  const stem = safeFileStem(suggestedStem(c.store.getState(), c.t('app.untitled')), 'design');
  return `${stem}-${c.t(`prod.report.fileSuffix.${kind}`)}.pdf`;
}

export function saveReportSettings(c: Controller, patch: Partial<ReportSettings>): void {
  const s = c.store.getState();
  const report = { ...s.production.report, ...patch };
  c.store.setState({ production: { ...s.production, report } });
  void c.root.host.saveSetting(PROD_SETTINGS.report, report).catch(() => undefined);
}

export function setDefaultSection(c: Controller, kind: ReportKind, key: ReportSectionKey, on: boolean): void {
  const cur = c.store.getState().production.report.sections;
  saveReportSettings(c, { sections: { ...cur, [kind]: { ...cur[kind], [key]: on } } });
}

const MAX_LOGO_BYTES = 2 * 1024 * 1024;

/** Pick a logo (PNG / JPEG ≤ 2 MB) and keep it in the report settings. */
export async function pickLogo(c: Controller): Promise<boolean> {
  const f = await c.root.host.openFile({ title: c.t('prod.report.logo'), filters: [{ name: c.t('files.images'), extensions: ['png', 'jpg', 'jpeg'] }] }).catch(() => null);
  if (!f) return false;
  const png = f.bytes[0] === 0x89 && f.bytes[1] === 0x50;
  const jpeg = f.bytes[0] === 0xff && f.bytes[1] === 0xd8;
  if ((!png && !jpeg) || f.bytes.length > MAX_LOGO_BYTES) {
    c.toast('error', c.t('prod.report.logoInvalid'));
    return false;
  }
  saveReportSettings(c, { logo: bytesToDataUrl(f.bytes, png ? 'image/png' : 'image/jpeg') });
  return true;
}
