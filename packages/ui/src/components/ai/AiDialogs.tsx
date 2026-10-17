// AI provider settings (presets, base URL, model list, API key in the OS keychain, test) and
// the one-time cloud consent dialog.

import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Cloud, HardDrive, KeyRound, LoaderCircle, Plug, Plus, RefreshCw, Trash2 } from 'lucide-react';
import type { AiProvider, AiProviderConfig } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { Modal } from '../common/Modal';
import { FieldRow, Select } from '../common/controls';
import { errorMessage } from '../../lib/format';

type Draft = AiProviderConfig & { apiKey: string; isNew: boolean; hasKey: boolean };

function toDraft(p: AiProvider | AiProviderConfig, isNew: boolean): Draft {
  const { ...cfg } = p as AiProvider;
  const hasKey = 'has_key' in p ? p.has_key : false;
  delete (cfg as Partial<AiProvider>).has_key;
  return { ...(cfg as AiProviderConfig), apiKey: '', isNew, hasKey };
}

function uniqueId(base: string, taken: string[]): string {
  let id = base;
  let i = 2;
  while (taken.includes(id)) id = `${base}-${i++}`;
  return id;
}

export function AiProvidersDialog({ editId, onClose }: { editId?: string; onClose: () => void }) {
  const { t } = useTranslation();
  const c = useController();
  const ai = c.engine.ai;
  const providers = useApp((s) => s.aiProviders);
  const [presets, setPresets] = useState<AiProviderConfig[]>([]);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [models, setModels] = useState<string[]>([]);
  const [status, setStatus] = useState<{ ok: boolean; message: string } | null>(null);
  const [working, setWorking] = useState<null | 'save' | 'test' | 'models'>(null);

  useEffect(() => {
    if (!ai) return;
    ai.presets().then(setPresets, () => setPresets([]));
  }, [ai]);

  useEffect(() => {
    const p = providers.find((x) => x.id === editId) ?? providers[0];
    if (p && !draft) setDraft(toDraft(p, false));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [providers, editId]);

  if (!ai) return null;

  const select = (p: AiProvider) => {
    setDraft(toDraft(p, false));
    setModels([]);
    setStatus(null);
  };

  const addPreset = (presetId: string) => {
    const preset = presets.find((p) => p.id === presetId);
    if (!preset) return;
    const id = uniqueId(preset.id, providers.map((p) => p.id));
    setDraft({ ...toDraft(preset, true), id, consented: false });
    setModels([]);
    setStatus(null);
  };

  const save = async (): Promise<boolean> => {
    if (!draft) return false;
    setWorking('save');
    try {
      const { apiKey, isNew: _n, hasKey: _h, ...config } = draft;
      void _n;
      void _h;
      await c.saveAiProvider(config, apiKey ? apiKey : null);
      setDraft({ ...draft, apiKey: '', isNew: false, hasKey: draft.hasKey || !!apiKey });
      return true;
    } catch (e) {
      setStatus({ ok: false, message: errorMessage(e) });
      return false;
    } finally {
      setWorking(null);
    }
  };

  const test = async () => {
    if (!draft || !(await save())) return;
    setWorking('test');
    try {
      setStatus(await ai.testProvider(draft.id));
    } catch (e) {
      setStatus({ ok: false, message: errorMessage(e) });
    } finally {
      setWorking(null);
    }
  };

  const loadModels = async () => {
    if (!draft || !(await save())) return;
    setWorking('models');
    try {
      setModels(await ai.listModels(draft.id));
    } catch (e) {
      setStatus({ ok: false, message: errorMessage(e) });
    } finally {
      setWorking(null);
    }
  };

  const remove = async () => {
    if (!draft) return;
    if (!draft.isNew) await c.removeAiProvider(draft.id);
    setDraft(null);
    setStatus(null);
  };

  const set = (patch: Partial<Draft>) => draft && setDraft({ ...draft, ...patch });

  return (
    <Modal open onClose={onClose} title={t('ai.providersTitle')} description={t('ai.providersDescription')} size="lg">
      <div className="k-ai-settings">
        <div className="k-ai-provider-list">
          {providers.map((p) => (
            <button key={p.id} type="button" className={`k-option${draft?.id === p.id ? ' selected' : ''}`} onClick={() => select(p)}>
              <span className="k-option-main">
                {p.local ? <HardDrive size={13} aria-hidden /> : <Cloud size={13} aria-hidden />} {p.name}
              </span>
              <span className="k-option-sub">{p.model}</span>
            </button>
          ))}
          <div className="k-add-provider">
            <Plus size={14} aria-hidden />
            <Select
              ariaLabel={t('ai.addProvider')}
              value=""
              options={[{ value: '', label: t('ai.addProvider') }, ...presets.map((p) => ({ value: p.id, label: p.name }))]}
              onChange={(v) => v && addPreset(v)}
            />
          </div>
        </div>
        {draft ? (
          <div className="k-ai-provider-form">
            <FieldRow label={t('ai.name')} htmlFor="k-ai-name">
              <input id="k-ai-name" className="k-input" value={draft.name} onChange={(e) => set({ name: e.target.value })} />
            </FieldRow>
            <FieldRow label={t('ai.baseUrl')} htmlFor="k-ai-url">
              <input id="k-ai-url" className="k-input" value={draft.base_url} spellCheck={false} onChange={(e) => set({ base_url: e.target.value })} />
            </FieldRow>
            <FieldRow label={t('ai.model')} htmlFor="k-ai-model">
              <div className="k-input-with-btn">
                <input id="k-ai-model" className="k-input" list="k-ai-models" value={draft.model} spellCheck={false} onChange={(e) => set({ model: e.target.value })} />
                <datalist id="k-ai-models">
                  {models.map((m) => (
                    <option key={m} value={m} />
                  ))}
                </datalist>
                <button type="button" className="k-icon-btn small" aria-label={t('ai.loadModels')} title={t('ai.loadModels')} onClick={() => void loadModels()} disabled={!!working}>
                  {working === 'models' ? <LoaderCircle size={14} className="k-spin" /> : <RefreshCw size={14} />}
                </button>
              </div>
            </FieldRow>
            {!draft.local && (
              <FieldRow label={t('ai.apiKey')} htmlFor="k-ai-key">
                <input
                  id="k-ai-key"
                  className="k-input"
                  type="password"
                  autoComplete="off"
                  value={draft.apiKey}
                  placeholder={draft.hasKey ? t('ai.keyStored') : t('ai.keyPlaceholder')}
                  onChange={(e) => set({ apiKey: e.target.value })}
                />
              </FieldRow>
            )}
            <p className="k-field-hint">
              <KeyRound size={12} aria-hidden /> {draft.local ? t('ai.localHint') : t('ai.keyHint')}
            </p>
            {status && <div className={`k-banner ${status.ok ? 'ok' : 'error'}`}>{status.message || (status.ok ? t('ai.testOk') : t('ai.testFailed'))}</div>}
            <div className="k-form-actions">
              <button type="button" className="k-btn ghost small danger" onClick={() => void remove()}>
                <Trash2 size={14} aria-hidden /> {t('ai.remove')}
              </button>
              <div className="k-grow" />
              <button type="button" className="k-btn small" onClick={() => void test()} disabled={!!working}>
                {working === 'test' ? <LoaderCircle size={14} className="k-spin" aria-hidden /> : <Plug size={14} aria-hidden />} {t('ai.test')}
              </button>
              <button type="button" className="k-btn primary small" onClick={() => void save()} disabled={!!working}>
                {t('common.save')}
              </button>
            </div>
          </div>
        ) : (
          <div className="k-ai-provider-form k-muted">{t('ai.pickPreset')}</div>
        )}
      </div>
    </Modal>
  );
}

export function AiConsentDialog({ provider, resolve }: { provider: AiProvider; resolve: (ok: boolean) => void }) {
  const { t } = useTranslation();
  const c = useController();
  const done = (ok: boolean) => {
    c.closeDialog();
    resolve(ok);
  };
  return (
    <Modal
      open
      onClose={() => done(false)}
      title={t('ai.consentTitle', { name: provider.name })}
      size="sm"
      footer={
        <>
          <button type="button" className="k-btn ghost" onClick={() => done(false)}>
            {t('common.cancel')}
          </button>
          <button type="button" className="k-btn primary" onClick={() => done(true)}>
            {t('ai.consentAllow')}
          </button>
        </>
      }
    >
      <p>{t('ai.consentBody', { name: provider.name, url: provider.base_url })}</p>
      <ul className="k-compact-list">
        <li>{t('ai.consentItem1')}</li>
        <li>{t('ai.consentItem2')}</li>
        <li>{t('ai.consentItem3')}</li>
      </ul>
      <p className="k-muted">{t('ai.consentFooter')}</p>
    </Modal>
  );
}
