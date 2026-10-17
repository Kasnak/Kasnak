import { useEffect, useState } from 'react';
import type { HostApi } from '@kasnak/engine-api';
import type { RestartInfo } from '@kasnak/engine-wasm';
import { noticeLanguage, restartNoticeText, type NoticeLanguage } from './restart';
import './restart-notice.css';

/** Non-blocking notice shown after the engine restarted (translated EN/TR, dismissable). */
export function RestartNotice({ info, host, onDismiss }: { info: RestartInfo; host: HostApi; onDismiss: () => void }) {
  const [lang, setLang] = useState<NoticeLanguage | null>(null);
  useEffect(() => {
    let alive = true;
    void noticeLanguage(host).then((l) => {
      if (alive) setLang(l);
    });
    return () => {
      alive = false;
    };
  }, [host, info]);
  if (!lang) return null;
  const text = restartNoticeText(info, lang);
  return (
    <div className="kw-restart" role={info.source ? 'status' : 'alert'} aria-live="polite" lang={lang}>
      <div className={`kw-restart-card${info.source ? '' : ' kw-restart-lost'}`} data-testid="restart-notice">
        <div className="kw-restart-text">
          <strong>{text.title}</strong> {text.body}
        </div>
        <button type="button" className="kw-restart-dismiss" onClick={onDismiss}>
          {text.dismiss}
        </button>
      </div>
    </div>
  );
}
