// Settings → "AI apps (MCP)" (D-32): let external AI apps (Claude Desktop, …) read and edit the
// open design. Off by default. Desktop: local endpoint + bearer token + ready-to-paste client
// snippets. Web: WebMCP availability. Both: recent tool calls.

import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Check, CircleAlert, Copy, Eye, EyeOff, Plug, RefreshCw, X } from 'lucide-react';
import { useApp, useController } from '../../app/context';
import { displayLabel } from '../../app/labels';
import { Switch } from '../common/controls';

export function McpSection({ focus }: { focus?: boolean }) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const status = useApp((s) => s.mcp);
  const [showToken, setShowToken] = useState(false);
  const ref = useRef<HTMLElement>(null);

  // Keep the activity list fresh while the settings are open.
  useEffect(() => {
    void c.loadMcp();
    const timer = setInterval(() => void c.loadMcp(), 4000);
    return () => clearInterval(timer);
  }, [c]);

  useEffect(() => {
    if (focus) ref.current?.scrollIntoView({ block: 'nearest' });
  }, [focus]);

  if (!c.engine.mcp) return null;
  const web = status?.transport === 'webmcp' || c.engine.platform === 'web';
  const enabled = !!status?.enabled;
  const unavailable = web && status !== null && !status.available;
  const time = (iso: string) => {
    try {
      return new Intl.DateTimeFormat(i18n.language, { timeStyle: 'medium' }).format(new Date(iso));
    } catch {
      return iso;
    }
  };

  return (
    <section className="k-mcp" ref={ref} aria-labelledby="k-mcp-title">
      <header className="k-mcp-header">
        <Plug size={16} aria-hidden className="k-accent" />
        <h3 id="k-mcp-title">{t('mcp.title')}</h3>
        <div className="k-grow" />
        <Switch checked={enabled} disabled={unavailable} label={t('mcp.enable')} onChange={(v) => void c.setMcpEnabled(v)} />
      </header>
      <p className="k-mcp-intro">{t('mcp.intro')}</p>
      <p className="k-muted k-mcp-privacy">{t(web ? 'mcp.privacyWeb' : 'mcp.privacy')}</p>

      {unavailable && (
        <div className="k-banner warning" role="note">
          <CircleAlert size={14} aria-hidden className="sev-warning" />
          <span>{t('mcp.webUnavailable')}</span>
        </div>
      )}
      {web && !unavailable && <p className="k-field-hint">{enabled ? t('mcp.webOn') : t('mcp.webOff')}</p>}

      {!web && enabled && status && (
        <div className="k-mcp-connection">
          {status.url && (
            <div className="k-mcp-row">
              <span className="k-field-label">{t('mcp.endpoint')}</span>
              <code className="k-mcp-code">{status.url}</code>
              <button type="button" className="k-icon-btn small" aria-label={t('mcp.copyEndpoint')} title={t('mcp.copyEndpoint')} onClick={() => void c.copyText(status.url!)}>
                <Copy size={14} />
              </button>
            </div>
          )}
          {status.token && (
            <div className="k-mcp-row">
              <span className="k-field-label">{t('mcp.token')}</span>
              <code className="k-mcp-code" aria-label={t('mcp.token')}>
                {showToken ? status.token : '•'.repeat(Math.min(24, status.token.length))}
              </code>
              <button
                type="button"
                className="k-icon-btn small"
                aria-label={showToken ? t('mcp.hideToken') : t('mcp.showToken')}
                title={showToken ? t('mcp.hideToken') : t('mcp.showToken')}
                onClick={() => setShowToken(!showToken)}
              >
                {showToken ? <EyeOff size={14} /> : <Eye size={14} />}
              </button>
              <button type="button" className="k-icon-btn small" aria-label={t('mcp.copyToken')} title={t('mcp.copyToken')} onClick={() => void c.copyText(status.token!)}>
                <Copy size={14} />
              </button>
              <button type="button" className="k-icon-btn small" aria-label={t('mcp.regenerate')} title={t('mcp.regenerateHint')} onClick={() => void c.regenerateMcpToken()}>
                <RefreshCw size={14} />
              </button>
            </div>
          )}
          {status.snippets.length > 0 && (
            <div className="k-mcp-snippets">
              <h4 className="k-mcp-h">{t('mcp.snippets')}</h4>
              {status.snippets.map((s) => (
                <div key={s.client} className="k-mcp-snippet">
                  <div className="k-mcp-snippet-head">
                    <span>{s.client}</span>
                    <button type="button" className="k-btn ghost small" aria-label={t('mcp.copySnippet', { client: s.client })} onClick={() => void c.copyText(s.text)}>
                      <Copy size={13} aria-hidden /> {t('mcp.copy')}
                    </button>
                  </div>
                  <pre className="k-mcp-pre">{s.text}</pre>
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      {enabled && (
        <div className="k-mcp-activity">
          <h4 className="k-mcp-h">{t('mcp.activity')}</h4>
          {!status?.activity.length ? (
            <p className="k-muted">{t('mcp.noActivity')}</p>
          ) : (
            <ul>
              {status.activity.slice(0, 12).map((a, i) => (
                <li key={`${a.at}-${i}`}>
                  {a.ok ? <Check size={13} className="sev-ok" aria-label={t('mcp.ok')} /> : <X size={13} className="sev-error" aria-label={t('mcp.failed')} />}
                  <span className="k-mcp-time">{time(a.at)}</span>
                  <code>{a.tool}</code>
                  {a.change && <span className="k-muted">· {displayLabel(t, a.change)}</span>}
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
    </section>
  );
}
