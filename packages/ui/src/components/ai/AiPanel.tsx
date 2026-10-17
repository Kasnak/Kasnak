// AI assistant panel (desktop, engine.ai): chat; replies with a proposal show the change list
// and Preview / Apply (one undo step) / Discard.

import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Bot, Check, Cloud, Eye, EyeOff, HardDrive, LoaderCircle, Send, Settings2, Sparkles, Trash2, TriangleAlert, X } from 'lucide-react';
import { useApp, useController } from '../../app/context';
import type { AiMessage } from '../../store/store';
import { Select } from '../common/controls';

export function AiPanel() {
  const { t } = useTranslation();
  const c = useController();
  const providers = useApp((s) => s.aiProviders);
  const providerId = useApp((s) => s.aiProviderId);
  const messages = useApp((s) => s.aiMessages);
  const busy = useApp((s) => s.aiBusy);
  const selection = useApp((s) => s.selection.length);
  const [text, setText] = useState('');
  const listRef = useRef<HTMLDivElement>(null);
  const provider = providers.find((p) => p.id === providerId);

  useEffect(() => {
    listRef.current?.scrollTo({ top: listRef.current.scrollHeight, behavior: 'smooth' });
  }, [messages.length, busy]);

  const send = () => {
    if (!text.trim() || busy) return;
    const v = text;
    setText('');
    void c.sendAi(v);
  };

  return (
    <section className="k-ai" aria-label={t('ai.title')}>
      <header className="k-ai-header">
        <Sparkles size={16} className="k-accent" aria-hidden />
        <h3>{t('ai.title')}</h3>
        <div className="k-grow" />
        {messages.length > 0 && (
          <button type="button" className="k-icon-btn small" aria-label={t('ai.clear')} title={t('ai.clear')} onClick={() => c.clearAiChat()}>
            <Trash2 size={14} />
          </button>
        )}
        <button type="button" className="k-icon-btn small" aria-label={t('ai.manage')} title={t('ai.manage')} onClick={() => c.openDialog({ kind: 'aiProviders' })}>
          <Settings2 size={14} />
        </button>
        <button type="button" className="k-icon-btn small" aria-label={t('common.close')} title={t('common.close')} onClick={() => c.store.setState({ aiOpen: false })}>
          <X size={14} />
        </button>
      </header>
      {providers.length === 0 ? (
        <div className="k-ai-empty">
          <Bot size={28} aria-hidden />
          <p>{t('ai.noProviders')}</p>
          <button type="button" className="k-btn primary small" onClick={() => c.openDialog({ kind: 'aiProviders' })}>
            {t('ai.addProvider')}
          </button>
        </div>
      ) : (
        <>
          <div className="k-ai-provider">
            <Select
              ariaLabel={t('ai.provider')}
              value={providerId ?? ''}
              options={providers.map((p) => ({ value: p.id, label: `${p.name} · ${p.model}` }))}
              onChange={(v) => c.setAiProvider(v)}
            />
            {provider && (
              <span className={`k-tag ${provider.local ? 'local' : 'cloud'}`} title={provider.local ? t('ai.localHint') : t('ai.cloudHint')}>
                {provider.local ? <HardDrive size={11} aria-hidden /> : <Cloud size={11} aria-hidden />}
                {provider.local ? t('ai.local') : t('ai.cloud')}
              </span>
            )}
          </div>
          <div className="k-ai-messages" ref={listRef} aria-live="polite">
            {messages.length === 0 && (
              <div className="k-ai-intro">
                <p>{t('ai.intro')}</p>
                {[t('ai.example1'), t('ai.example2'), t('ai.example3')].map((ex) => (
                  <button key={ex} type="button" className="k-ai-example" onClick={() => setText(ex)}>
                    {ex}
                  </button>
                ))}
              </div>
            )}
            {messages.map((m) => (
              <AiMessageView key={m.id} m={m} />
            ))}
            {busy && (
              <div className="k-ai-msg assistant pending">
                <LoaderCircle size={14} className="k-spin" aria-hidden /> {t('ai.thinking')}
              </div>
            )}
          </div>
          <div className="k-ai-composer">
            <textarea
              className="k-textarea"
              rows={2}
              value={text}
              placeholder={selection ? t('ai.placeholderSel', { count: selection }) : t('ai.placeholder')}
              aria-label={t('ai.message')}
              onChange={(e) => setText(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && !e.shiftKey) {
                  e.preventDefault();
                  send();
                }
              }}
            />
            <button type="button" className="k-btn primary icon" aria-label={t('ai.send')} title={t('ai.send')} disabled={!text.trim() || busy || !providerId} onClick={send}>
              <Send size={15} />
            </button>
          </div>
        </>
      )}
    </section>
  );
}

function AiMessageView({ m }: { m: AiMessage }) {
  const { t } = useTranslation();
  const c = useController();
  // A proposal carries whole objects: applying it after later edits would undo them.
  const stale = useApp((s) => m.revision !== undefined && m.revision !== s.doc.revision);
  if (m.role === 'user') return <div className="k-ai-msg user">{m.content}</div>;
  if (m.role === 'error')
    return (
      <div className="k-ai-msg error" role="alert">
        <strong>{t('ai.errorTitle')}</strong>
        <span>{m.content}</span>
        <span className="k-muted">{t('ai.errorHint')}</span>
      </div>
    );
  const turn = m.turn;
  return (
    <div className="k-ai-msg assistant">
      <div className="k-ai-reply">{m.content}</div>
      {turn?.proposal && (
        <div className={`k-ai-proposal ${m.status ?? ''}`}>
          <div className="k-ai-proposal-title">{t('ai.proposal', { count: turn.changes.length })}</div>
          <ul>
            {turn.changes.map((ch, i) => (
              <li key={i}>{ch}</li>
            ))}
          </ul>
          {m.status === 'applied' ? (
            <div className="k-ai-status ok">
              <Check size={13} aria-hidden /> {t('ai.applied')}
            </div>
          ) : m.status === 'discarded' ? (
            <div className="k-ai-status">{t('ai.discarded')}</div>
          ) : (
            <div className="k-ai-actions">
              <button type="button" className={`k-btn small${m.status === 'previewing' ? ' active' : ''}`} onClick={() => c.previewAi(m.id)}>
                {m.status === 'previewing' ? <EyeOff size={13} aria-hidden /> : <Eye size={13} aria-hidden />}
                {m.status === 'previewing' ? t('ai.endPreview') : t('ai.preview')}
              </button>
              <button type="button" className="k-btn primary small" disabled={stale} onClick={() => void c.applyAi(m.id)}>
                <Check size={13} aria-hidden /> {t('ai.apply')}
              </button>
              <button type="button" className="k-btn ghost small" onClick={() => c.discardAi(m.id)}>
                {t('ai.discard')}
              </button>
              {stale && (
                <p className="k-ai-stale" role="note">
                  <TriangleAlert size={13} aria-hidden className="sev-warning" /> {t('ai.stale')}
                </p>
              )}
            </div>
          )}
        </div>
      )}
      {turn?.usage && (
        <div className="k-ai-usage">
          {t('ai.usage', { input: turn.usage.input_tokens, output: turn.usage.output_tokens })}
        </div>
      )}
    </div>
  );
}
