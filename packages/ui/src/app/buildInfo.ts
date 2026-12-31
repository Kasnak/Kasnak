// ui-fn (arrange/digitize), D-65: the version shown in Help ▸ About Kasnak and in the Settings
// footer. Hosts fill `HostApi.buildInfo` from their Vite build (`__KASNAK_BUILD__`); a "+" after
// the commit means the build was made from uncommitted changes. Without it (older hosts, the mock
// engine) the UI package's own version is shown with "dev".

import type { BuildInfo, HostApi } from '@kasnak/engine-api';
import { version as packageVersion } from '../../package.json';

export const LICENCE = 'AGPL-3.0-or-later';
export const WEBSITE = 'https://kasnak.org';
/** Google Play and the App Store want this link inside the app too. */
export const PRIVACY = 'https://kasnak.org/privacy/';
export const SOURCE = 'https://github.com/Kasnak/Kasnak';
export { packageVersion };

export interface ShownBuild {
  version: string;
  /** Short commit without the "+", or "dev". */
  commit: string;
  /** Built from uncommitted changes ("+" after the commit). */
  dirty: boolean;
  /** An unstamped build (no build info, or commit "dev"). */
  dev: boolean;
  /** Build time (ISO), or null when unknown. */
  built: string | null;
}

export function shownBuild(host: Pick<HostApi, 'buildInfo'>): ShownBuild {
  const b: BuildInfo | undefined = host.buildInfo;
  if (!b) return { version: packageVersion, commit: 'dev', dirty: false, dev: true, built: null };
  const raw = (b.commit || 'dev').trim();
  const dirty = raw.endsWith('+');
  const commit = dirty ? raw.slice(0, -1) : raw;
  const built = b.built && !Number.isNaN(Date.parse(b.built)) ? b.built : null;
  return { version: b.version || packageVersion, commit: commit || 'dev', dirty, dev: commit === 'dev' || !commit, built };
}

/** The build time in the reader's local time and language ("27 Eki 2026 14:03"). */
export function builtText(iso: string | null, language: string): string | null {
  if (!iso) return null;
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return null;
  return d.toLocaleString(language, { year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
}

/** "0.2.0" · "0.2.0 (dev)" · "0.2.0 · dd8fa8b+" — the one-line version. */
export function versionLine(b: ShownBuild): string {
  if (b.dev) return `${b.version} (dev)`;
  return `${b.version} · ${b.commit}${b.dirty ? '+' : ''}`;
}

/** Plain text for a bug report (the About dialog's Copy button). */
export function buildReport(b: ShownBuild, platform: string, language: string, userAgent = ''): string {
  return [
    `Kasnak ${b.version} (${platform})`,
    `Commit: ${b.commit}${b.dirty ? '+ (uncommitted changes)' : ''}`,
    `Built: ${b.built ?? 'unknown'}`,
    `Licence: ${LICENCE}`,
    `Language: ${language}`,
    ...(userAgent ? [`System: ${userAgent}`] : []),
  ].join('\n');
}
