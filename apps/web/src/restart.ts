// Engine crash → restart handling for the web app (QA bug B6): a tiny event channel from
// createWasmEngine's onRestart to the React tree, the notice texts (EN/TR), and the engine
// wrapper used when KasnakApp is remounted after a restart.

import type { EngineApi, HostApi } from '@kasnak/engine-api';
import type { RestartInfo } from '@kasnak/engine-wasm';

export interface RestartChannel {
  emit(info: RestartInfo): void;
  subscribe(listener: (info: RestartInfo) => void): () => void;
}

export function createRestartChannel(): RestartChannel {
  const listeners = new Set<(info: RestartInfo) => void>();
  let pending: RestartInfo | null = null; // a restart before the app subscribed
  return {
    emit(info) {
      if (listeners.size === 0) pending = info;
      for (const l of listeners) l(info);
    },
    subscribe(listener) {
      listeners.add(listener);
      if (pending) {
        const p = pending;
        pending = null;
        listener(p);
      }
      return () => listeners.delete(listener);
    },
  };
}

// ----- texts -------------------------------------------------------------------------------

export type NoticeLanguage = 'en' | 'tr';

/** The UI's language setting (packages/ui SETTINGS.language), stored by the web HostApi. */
const UI_LANGUAGE_SETTING = 'ui.language';
/** The UI's default-machine setting (packages/ui SETTINGS.machine). */
const UI_DEFAULT_MACHINE_SETTING = 'ui.defaultMachine';

/** Same rule as the UI: the saved language, else the browser language (tr → Turkish). */
export async function noticeLanguage(host: HostApi): Promise<NoticeLanguage> {
  try {
    const saved = await host.loadSetting<string>(UI_LANGUAGE_SETTING);
    if (saved === 'tr' || saved === 'en') return saved;
  } catch {
    // fall through
  }
  const nav = (typeof navigator !== 'undefined' ? navigator.language : 'en').toLowerCase();
  return nav.startsWith('tr') ? 'tr' : 'en';
}

const TEXTS = {
  en: {
    title: 'The engine restarted after an error.',
    live: 'Your work was restored as it was at {time}. Changes since then may be lost. Undo history was cleared.',
    autosave:
      'Your work was restored from the last autosave ({time}). Changes since then may be lost. Undo history was cleared.',
    none: 'Your work could not be restored, so a new design was started. If you saved a .kas file, open it again.',
    dismiss: 'Dismiss',
  },
  tr: {
    title: 'Bir hata nedeniyle motor yeniden başlatıldı.',
    live: 'Çalışmanız {time} itibarıyla olduğu hâliyle geri yüklendi. Bu saatten sonraki değişiklikler kaybolmuş olabilir. Geri alma geçmişi temizlendi.',
    autosave:
      'Çalışmanız son otomatik kayıttan ({time}) geri yüklendi. Bu saatten sonraki değişiklikler kaybolmuş olabilir. Geri alma geçmişi temizlendi.',
    none: 'Çalışmanız geri yüklenemedi, bu yüzden yeni bir tasarım başlatıldı. Kaydettiğiniz bir .kas dosyası varsa yeniden açın.',
    dismiss: 'Kapat',
  },
} as const;

function formatTime(iso: string, lang: NoticeLanguage): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  const locale = lang === 'tr' ? 'tr-TR' : 'en-US';
  const sameDay = d.toDateString() === new Date().toDateString();
  return new Intl.DateTimeFormat(locale, {
    ...(sameDay ? {} : { day: 'numeric', month: 'short' }),
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  }).format(d);
}

export interface NoticeText {
  title: string;
  body: string;
  dismiss: string;
}

export function restartNoticeText(info: RestartInfo, lang: NoticeLanguage): NoticeText {
  const t = TEXTS[lang];
  const time = info.savedAt ? formatTime(info.savedAt, lang) : '';
  const body = info.source === 'live' ? t.live : info.source === 'autosave' ? t.autosave : t.none;
  return { title: t.title, body: body.replace('{time}', time), dismiss: t.dismiss };
}

// ----- remount ------------------------------------------------------------------------------

/**
 * The engine handed to a KasnakApp remounted after a restart. The engine is the same; the host
 * suppresses, once, two startup steps of the UI's init() that must not run on a restored
 * document: the recovery dialog (the document was just restored) and applying the default
 * machine (it would overwrite the restored design's machine).
 * Interim until the UI can resync without a remount (see docs/web.md, "Crashes").
 */
export function engineAfterRestart(engine: EngineApi): EngineApi {
  const base = engine.host;
  let recoveryAsked = false;
  let machineAsked = false;
  const host: HostApi = {
    ...base,
    async takeRecovery() {
      if (!recoveryAsked) {
        recoveryAsked = true;
        return null;
      }
      return base.takeRecovery();
    },
    async loadSetting<T>(key: string): Promise<T | null> {
      if (key === UI_DEFAULT_MACHINE_SETTING && !machineAsked) {
        machineAsked = true;
        return null;
      }
      return base.loadSetting<T>(key);
    },
  };
  return { ...engine, host };
}
