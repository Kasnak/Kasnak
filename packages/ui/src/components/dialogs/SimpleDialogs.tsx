// Settings, unsaved-changes guard, crash recovery, keyboard shortcuts.

import { useTranslation } from 'react-i18next';
import { Monitor, Moon, Sun } from 'lucide-react';
import type { RecoveryInfo } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { LANGUAGES } from '../../i18n';
import { Modal } from '../common/Modal';
import { FieldRow, Segmented } from '../common/controls';
import { useActions } from '../../app/useActions';
import { formatCombo } from '../../app/actions';
import { McpSection } from './McpSection';
import type { ConfirmChoice, Language, ThemePref } from '../../store/store';

export function SettingsDialog({ onClose, section }: { onClose: () => void; section?: 'mcp' }) {
  const { t } = useTranslation();
  const c = useController();
  const language = useApp((s) => s.language);
  const theme = useApp((s) => s.theme);
  return (
    <Modal open onClose={onClose} title={t('settings.title')} size={c.engine.mcp ? 'md' : 'sm'}>
      <FieldRow label={t('settings.language')}>
        <Segmented<Language>
          ariaLabel={t('settings.language')}
          value={language}
          options={LANGUAGES.map((l) => ({ value: l.id, label: l.name }))}
          onChange={(v) => void c.setLanguage(v)}
        />
      </FieldRow>
      <FieldRow label={t('settings.theme')}>
        <Segmented<ThemePref>
          ariaLabel={t('settings.theme')}
          value={theme}
          options={[
            { value: 'system', label: <Monitor size={15} />, title: t('settings.themeSystem') },
            { value: 'light', label: <Sun size={15} />, title: t('settings.themeLight') },
            { value: 'dark', label: <Moon size={15} />, title: t('settings.themeDark') },
          ]}
          onChange={(v) => c.setTheme(v)}
        />
      </FieldRow>
      {c.engine.ai && (
        <FieldRow label={t('ai.providers')}>
          <button type="button" className="k-btn small" onClick={() => c.openDialog({ kind: 'aiProviders' })}>
            {t('ai.manage')}
          </button>
        </FieldRow>
      )}
      <McpSection focus={section === 'mcp'} />
      <p className="k-muted k-settings-about">{t('settings.about')}</p>
    </Modal>
  );
}

export function UnsavedDialog({ resolve }: { resolve: (c: ConfirmChoice) => void }) {
  const { t } = useTranslation();
  const c = useController();
  const done = (choice: ConfirmChoice) => {
    c.closeDialog();
    resolve(choice);
  };
  return (
    <Modal
      open
      onClose={() => done('cancel')}
      title={t('unsaved.title')}
      description={t('unsaved.description')}
      size="sm"
      footer={
        <>
          <button type="button" className="k-btn ghost" onClick={() => done('cancel')}>
            {t('common.cancel')}
          </button>
          <button type="button" className="k-btn danger-ghost" onClick={() => done('discard')}>
            {t('unsaved.discard')}
          </button>
          <button type="button" className="k-btn primary" autoFocus onClick={() => done('save')}>
            {t('unsaved.save')}
          </button>
        </>
      }
    >
      <span />
    </Modal>
  );
}

export function RecoveryDialog({ info }: { info: RecoveryInfo }) {
  const { t, i18n } = useTranslation();
  const c = useController();
  let when = info.savedAt;
  try {
    when = new Intl.DateTimeFormat(i18n.language, { dateStyle: 'medium', timeStyle: 'short' }).format(new Date(info.savedAt));
  } catch {
    /* keep raw */
  }
  return (
    <Modal
      open
      onClose={() => c.declineRecovery()}
      title={t('recovery.title')}
      description={t('recovery.description', { name: info.name || t('app.untitled'), when })}
      size="sm"
      footer={
        <>
          <button type="button" className="k-btn ghost" onClick={() => c.declineRecovery()}>
            {t('recovery.discard')}
          </button>
          <button type="button" className="k-btn primary" autoFocus onClick={() => void c.restoreRecovery(info)}>
            {t('recovery.restore')}
          </button>
        </>
      }
    >
      <span />
    </Modal>
  );
}

export function ShortcutsDialog({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const actions = useActions().filter((a) => a.keys?.length);
  const groups = ['file', 'edit', 'view', 'tools', 'help'] as const;
  const extra: [string, string][] = [
    ['shortcuts.pan', t('shortcuts.panKeys')],
    ['shortcuts.zoom', t('shortcuts.zoomKeys')],
    ['shortcuts.nudge', t('shortcuts.nudgeKeys')],
    ['shortcuts.constrain', 'Shift'],
    ['shortcuts.finishPath', t('shortcuts.finishKeys')],
    ['shortcuts.cancel', 'Esc'],
  ];
  return (
    <Modal open onClose={onClose} title={t('help.shortcuts')} size="lg">
      <div className="k-shortcuts">
        {groups.map((g) => (
          <div key={g} className="k-shortcut-group">
            <h4>{t(`menu.${g === 'tools' ? 'tools' : g}`)}</h4>
            <dl>
              {actions
                .filter((a) => a.group === g)
                .map((a) => (
                  <div key={a.id} className="k-shortcut-row">
                    <dt>{t(a.label)}</dt>
                    <dd>
                      {a.keys!.slice(0, 2).map((k) => (
                        <kbd key={k} className="k-kbd">
                          {formatCombo(k)}
                        </kbd>
                      ))}
                    </dd>
                  </div>
                ))}
            </dl>
          </div>
        ))}
        <div className="k-shortcut-group">
          <h4>{t('shortcuts.canvas')}</h4>
          <dl>
            {extra.map(([k, v]) => (
              <div key={k} className="k-shortcut-row">
                <dt>{t(k)}</dt>
                <dd>
                  <kbd className="k-kbd">{v}</kbd>
                </dd>
              </div>
            ))}
          </dl>
        </div>
      </div>
    </Modal>
  );
}
