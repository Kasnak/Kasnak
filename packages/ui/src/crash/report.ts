// MA-15: crash logs and the text of "Report a problem". Nothing here sends anything: the report is
// copied by the user or put into a GitHub link that only their own browser opens.

import type { CrashApi, CrashLog, HostApi } from '@kasnak/engine-api';
import { buildReport, type ShownBuild } from '../app/buildInfo';

export const ISSUE_URL = 'https://github.com/Kasnak/Kasnak/issues/new';
/** GitHub answers longer links with "414 URI too long" (about 8 KB). */
export const MAX_ISSUE_URL = 8000;
export const CUT_NOTE = '[Cut to fit the link. Use “Copy report” in Kasnak for the full text.]';
export const LOCAL_KEY = 'kasnak:crashes';
const KEEP = 10;

/** Hosts without crash logs (web, tests): the last 10 errors in localStorage. */
export function localCrashes(storage: Storage | undefined = globalThis.localStorage): CrashApi {
  const read = (): CrashLog[] => {
    try {
      const list: unknown = JSON.parse(storage?.getItem(LOCAL_KEY) ?? '[]');
      return Array.isArray(list) ? (list as CrashLog[]) : [];
    } catch {
      return [];
    }
  };
  return {
    async write(text) {
      const at = new Date().toISOString();
      const list = [...read(), { name: `error-${at}`, text: `Time: ${at}\n${text}` }].slice(-KEEP);
      try {
        storage?.setItem(LOCAL_KEY, JSON.stringify(list));
      } catch {
        // storage full or switched off: the error is only lost
      }
    },
    async status() {
      return { os: globalThis.navigator?.userAgent ?? '', latest: read().at(-1) ?? null, uncleanExit: false };
    },
  };
}

export function crashesOf(host: HostApi): CrashApi {
  return host.crashes ?? localCrashes();
}

/** Readable text of a thrown value: kind, message, stack and (React) component stack. */
export function errorText(kind: string, error: unknown, componentStack?: string | null): string {
  const e = error instanceof Error ? error : null;
  const head = e ? `${e.name}: ${e.message}` : String(error);
  return [`${kind}: ${head}`, e?.stack, componentStack ? `Components:${componentStack}` : ''].filter(Boolean).join('\n');
}

const written = new WeakMap<HostApi, Set<string>>();

/** Log a UI error through the host: each message once per page, at most 5 (a loop can't flood the folder). */
export function recordError(host: HostApi, kind: string, error: unknown, componentStack?: string | null): void {
  const seen = written.get(host) ?? new Set<string>();
  written.set(host, seen);
  const text = errorText(kind, error, componentStack);
  const key = text.split('\n')[0];
  if (seen.has(key) || seen.size >= 5) return;
  seen.add(key);
  void crashesOf(host)
    .write(text)
    .catch(() => undefined);
}

export interface ReportInput {
  what: string;
  build: ShownBuild;
  platform: string;
  language: string;
  os: string;
  /** The crash log to include, or null. */
  log: CrashLog | null;
}

/** The report as plain text (English labels: it goes to the developers). */
export function reportText({ what, build, platform, language, os, log }: ReportInput): string {
  const lines = ['What happened:', what.trim() || '(not described)', '', buildReport(build, platform, language, os)];
  if (log) lines.push('', `Crash log (${log.name}):`, '```', log.text.trimEnd(), '```');
  return lines.join('\n');
}

export function reportTitle(what: string, version: string): string {
  const first = what.trim().split('\n')[0].trim();
  const short = first.length > 80 ? `${first.slice(0, 79)}…` : first;
  return `${short || 'Problem report'} (Kasnak ${version})`;
}

/** The "new issue" link with title and body filled in; the body is cut so the link stays under `max`. */
export function issueUrl(title: string, body: string, max = MAX_ISSUE_URL): string {
  const make = (b: string) => `${ISSUE_URL}?title=${encodeURIComponent(title)}&body=${encodeURIComponent(b)}`;
  if (make(body).length <= max) return make(body);
  // whole code points, so a cut never splits a surrogate pair (encodeURIComponent would throw)
  const chars = Array.from(body);
  const cut = (n: number) => `${chars.slice(0, n).join('')}\n\n${CUT_NOTE}`;
  let lo = 0;
  let hi = chars.length;
  while (lo < hi) {
    const mid = Math.ceil((lo + hi) / 2);
    if (make(cut(mid)).length <= max) lo = mid;
    else hi = mid - 1;
  }
  return make(cut(lo));
}
