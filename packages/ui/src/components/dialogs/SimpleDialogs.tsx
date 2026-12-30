// Settings, unsaved-changes guard, crash recovery, keyboard shortcuts.

import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Monitor, Moon, Sun } from 'lucide-react';
import type { RecoveryInfo } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { LANGUAGES } from '../../i18n';
import { Modal } from '../common/Modal';
import { FieldRow, NumberField, Segmented, Select, SwitchRow } from '../common/controls';
import { McpSection } from './McpSection';
import { documentName, UI_STYLES, type ConfirmChoice, type Language, type RecoveryItem, type ThemePref } from '../../store/store';
// ui-shell (K1/K2): interface size / touch (CU-09), grid (CV-04), shortcuts (CU-03), quick strip (CU-05)
import { UnitsPicker } from '../panels/UnitsPicker';
import { setGridPrefs, setQuickStrip, setTouchMode, setUiScale } from '../../shell/install';
import { UI_SCALE_STEPS } from '../../shell/prefs';
import { VersionFooter } from './AboutDialog'; // ui-fn (arrange/digitize), D-65
import { UPDATE_SETTINGS } from '../../app/updates';
import { QuickZoneSetting } from '../../quickbar/QuickZone'; // the selection bar's Quick zone on / off

/** The interface language (Settings, welcome dialog): each language in its own name, machine-translated ones marked beta. */
export function LanguageSelect() {
  const { t } = useTranslation();
  const c = useController();
  const language = useApp((s) => s.language);
  return (
    <Select<Language>
      ariaLabel={t('settings.language')}
      value={language}
      options={LANGUAGES.map((l) => ({ value: l.id, label: 'beta' in l ? `${l.name} · ${t('settings.beta')}` : l.name }))}
      onChange={(v) => void c.setLanguage(v)}
    />
  );
}

/** D-68: the quiet update check. */
function UpdatesSwitch() {
  const { t } = useTranslation();
  const c = useController();
  const [on, setOn] = useState(true);
  useEffect(() => {
    void c.root.host.loadSetting<boolean>(UPDATE_SETTINGS.auto).then((v) => setOn(v !== false), () => undefined);
  }, [c]);
  const change = (v: boolean) => {
    setOn(v);
    void c.root.host.saveSetting(UPDATE_SETTINGS.auto, v).catch(() => undefined);
  };
  return <SwitchRow label={t('updates.auto')} checked={on} hint={t(c.root.host.updates?.reloads ? 'updates.autoHintWeb' : 'updates.autoHint')} onChange={change} />;
}

/** D-69: the interface style, three cards with a sketch of each layout. */
export function StylePicker() {
  const { t } = useTranslation();
  const c = useController();
  const uiStyle = useApp((s) => s.uiStyle);
  return (
    <div className="k-style-picker">
      <span className="k-field-label" id="k-style-label">
        {t('settings.style')}
      </span>
      <div
        className="k-style-cards"
        role="radiogroup"
        aria-labelledby="k-style-label"
        onKeyDown={(e) => {
          const d = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 0;
          if (!d) return;
          e.preventDefault();
          const next = UI_STYLES[(UI_STYLES.indexOf(uiStyle) + d + UI_STYLES.length) % UI_STYLES.length];
          c.setUiStyle(next);
          e.currentTarget.querySelector<HTMLElement>(`[data-style="${next}"]`)?.focus();
        }}
      >
        {UI_STYLES.map((s) => (
          <button
            key={s}
            type="button"
            role="radio"
            aria-checked={uiStyle === s}
            tabIndex={uiStyle === s ? 0 : -1}
            className={`k-style-card${uiStyle === s ? ' on' : ''}`}
            data-style={s}
            onClick={() => c.setUiStyle(s)}
          >
            <span className="k-style-sketch" aria-hidden>
              <i className="k-sk-top" />
              <i className="k-sk-tools" />
              <i className="k-sk-canvas" />
              <i className="k-sk-right" />
            </span>
            <span className="k-style-name">{t(`settings.styles.${s}.name`)}</span>
            <span className="k-style-desc">{t(`settings.styles.${s}.desc`)}</span>
          </button>
        ))}
      </div>
    </div>
  );
}

/** Grid spacing (CV-04): automatic, or fixed with a major line every n lines (Settings, the ruler corner's popover). */
export function GridFields() {
  const { t } = useTranslation();
  const c = useController();
  const grid = useApp((s) => s.gridPrefs);
  return (
    <>
      <SwitchRow label={t('shell.grid.auto')} checked={grid.auto} hint={t('shell.grid.autoHint')} onChange={(v) => setGridPrefs(c, { auto: v })} />
      {!grid.auto && (
        <>
          <NumberField label={t('shell.grid.spacing')} value={grid.spacing} min={0.5} max={100} step={0.5} decimals={2} unit="mm" onCommit={(v) => setGridPrefs(c, { spacing: v })} />
          <NumberField
            label={t('shell.grid.majorEvery')}
            value={grid.majorEvery}
            min={2}
            max={20}
            step={1}
            decimals={0}
            unit={t('shell.grid.lines')}
            onCommit={(v) => setGridPrefs(c, { majorEvery: Math.round(v) })}
          />
        </>
      )}
      <p className="k-field-hint">{t('shell.grid.origin')}</p>
    </>
  );
}

export function SettingsDialog({ onClose, section }: { onClose: () => void; section?: 'mcp' }) {
  const { t } = useTranslation();
  const c = useController();
  const theme = useApp((s) => s.theme);
  const uiScale = useApp((s) => s.uiScale);
  const touchMode = useApp((s) => s.touchMode);
  const quickCount = useApp((s) => s.quickStrip.length);
  const customKeys = useApp((s) => Object.keys(s.shortcutOverrides).length);
  return (
    <Modal open onClose={onClose} title={t('settings.title')} size="md" footer={<VersionFooter /> /* ui-fn (arrange/digitize), D-65 */}>
      <FieldRow label={t('settings.language')}>
        <LanguageSelect />
      </FieldRow>
      <p className="k-field-hint">{t('settings.betaNote')}</p>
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
      <StylePicker />
      <h4 className="k-settings-heading">{t('shell.ui.title')}</h4>
      <FieldRow label={t('shell.ui.scale')} stacked>
        <Segmented<string>
          ariaLabel={t('shell.ui.scale')}
          value={String(uiScale)}
          options={UI_SCALE_STEPS.map((v) => ({ value: String(v), label: `${Math.round(v * 100)} %` }))}
          onChange={(v) => setUiScale(c, Number(v))}
        />
      </FieldRow>
      <p className="k-field-hint">{t('shell.ui.scaleHint')}</p>
      <SwitchRow label={t('shell.ui.touch')} checked={touchMode} hint={t('shell.ui.touchHint')} onChange={(v) => setTouchMode(c, v)} />
      <UnitsPicker />
      <QuickZoneSetting />
      <h4 className="k-settings-heading">{t('shell.grid.title')}</h4>
      <GridFields />
      <h4 className="k-settings-heading">{t('shell.ui.shortcuts')}</h4>
      <FieldRow label={t('shell.ui.shortcuts')}>
        <button type="button" className="k-btn small" onClick={() => c.openDialog({ kind: 'shortcuts', edit: true })}>
          {t('shell.ui.customise')}
          {customKeys > 0 && <span className="k-badge accent">{customKeys}</span>}
        </button>
      </FieldRow>
      <FieldRow label={t('shell.ui.quickStrip')}>
        <span className="k-settings-inline">
          <span className="k-badge">{quickCount}</span>
          {quickCount > 0 && (
            <button type="button" className="k-btn small ghost" onClick={() => setQuickStrip(c, [])}>
              {t('shell.quick.clear')}
            </button>
          )}
        </span>
      </FieldRow>
      <p className="k-field-hint k-key-words">{t('shell.quick.hint')}</p>
      {c.engine.ai && (
        <FieldRow label={t('ai.providers')}>
          <button type="button" className="k-btn small" onClick={() => c.openDialog({ kind: 'aiProviders' })}>
            {t('ai.manage')}
          </button>
        </FieldRow>
      )}
      <McpSection focus={section === 'mcp'} />
      {c.root.host.updates && <UpdatesSwitch />}
      <p className="k-muted k-settings-about">
        {t('settings.about')} {c.engine.platform === 'web' && t('settings.aboutWeb')}
      </p>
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
 * time, a checkbox each; the chosen ones open in their own tabs, the others are discarded. Closing the
 * question answers nothing: the work is kept and offered again next time.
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
      onClose={() => c.closeDialog()}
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

// The shortcuts list and editor (CU-03) live in ShortcutsDialog.tsx (ui-shell).
export { ShortcutsDialog } from './ShortcutsDialog';
