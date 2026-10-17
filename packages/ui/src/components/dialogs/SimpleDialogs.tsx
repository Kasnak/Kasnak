// Settings, unsaved-changes guard, crash recovery, keyboard shortcuts.

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Monitor, Moon, Sun } from 'lucide-react';
import type { RecoveryInfo } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { LANGUAGES } from '../../i18n';
import { Modal } from '../common/Modal';
import { FieldRow, Segmented } from '../common/controls';
import { useActions } from '../../app/useActions';
import { formatCombo, tabCombos } from '../../app/actions';
import { McpSection } from './McpSection';
import { documentName, type ConfirmChoice, type Language, type RecoveryItem, type ThemePref } from '../../store/store';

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
  const name = useApp((s) => documentName(s, t('app.untitled')));
  const done = (choice: ConfirmChoice) => {
    c.closeDialog();
    resolve(choice);
  };
  return (
    <Modal
      open
      onClose={() => done('cancel')}
      title={t('unsaved.title')}
      description={t('unsaved.descriptionNamed', { name })}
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

/**
 * Unsaved work from the last session (UX F26): neutral wording, every design with its name and
 * time, a checkbox each; the chosen ones open in their own tabs, the others are discarded.
 */
export function RecoveryDialog({ info, items }: { info: RecoveryInfo; items?: RecoveryItem[] }) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const all: RecoveryItem[] = items?.length ? items : [info];
  const [chosen, setChosen] = useState<boolean[]>(() => all.map(() => true));
  const when = (at: string) => {
    try {
      return new Intl.DateTimeFormat(i18n.language, { dateStyle: 'medium', timeStyle: 'short' }).format(new Date(at));
    } catch {
      return at;
    }
  };
  const many = all.length > 1;
  const picked = all.filter((_, i) => chosen[i]);
  const restore = () => {
    const rest = all.filter((_, i) => !chosen[i]);
    if (rest.length) c.declineRecovery(rest);
    if (!picked.length) return;
    void (picked.length > 1 ? c.restoreRecoveries(picked) : c.restoreRecovery(picked[0]));
  };
  return (
    <Modal
      open
      onClose={() => c.declineRecovery(all)}
      title={t('recovery.title')}
      description={many ? t('recovery.descriptionMany', { count: all.length }) : t('recovery.description', { name: info.name || t('app.untitled'), when: when(info.savedAt) })}
      size="sm"
      footer={
        <>
          <button type="button" className="k-btn ghost" onClick={() => c.declineRecovery(all)}>
            {many ? t('recovery.discardAll') : t('recovery.discard')}
          </button>
          <button type="button" className="k-btn primary" autoFocus disabled={!picked.length} onClick={restore}>
            {!many ? t('recovery.restore') : picked.length === all.length ? t('recovery.restoreAll') : t('recovery.restoreSelected', { count: picked.length })}
          </button>
        </>
      }
    >
      {many ? (
        <ul className="k-recovery-list">
          {all.map((r, i) => (
            <li key={r.docKey ?? i}>
              <label className="k-check">
                <input type="checkbox" checked={chosen[i]} onChange={(e) => setChosen((cur) => cur.map((v, j) => (j === i ? e.target.checked : v)))} />
                <span className="k-strong">{r.name || t('app.untitled')}</span> <span className="k-muted">{when(r.savedAt)}</span>
              </label>
            </li>
          ))}
        </ul>
      ) : (
        <span />
      )}
    </Modal>
  );
}

export function ShortcutsDialog({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const c = useController();
  const actions = useActions().filter((a) => a.keys?.length);
  const groups = ['file', 'edit', 'view', 'tools', 'help'] as const;
  const extra: [string, string][] = [
    ['shortcuts.pan', t('shortcuts.panKeys')],
    ['shortcuts.zoom', t('shortcuts.zoomKeys')],
    ['shortcuts.nudge', t('shortcuts.nudgeKeys')],
    ['shortcuts.constrain', 'Shift'],
    ['shortcuts.finishPath', t('shortcuts.finishKeys')],
    ['shortcuts.cancel', 'Esc'],
    ...(c.tabsSupported ? ([['shortcuts.gotoTab', t('shortcuts.gotoTabKeys', { mod: formatCombo(tabCombos(c.engine.platform === 'web').goto) })]] as [string, string][]) : []),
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
