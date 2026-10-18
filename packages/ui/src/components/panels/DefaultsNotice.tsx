// "Update to current defaults" (D-31, D-48, D-53): a design made with older generation defaults
// keeps sewing as it was made; a quiet notice in the Design panel (and a palette action) lets the
// user switch it to the current defaults — one undo step. With `engine.upgradeDefaults` the engine
// also moves settings the user never changed (old fixed satin density, old lock stitches) to the
// new defaults; older engines only get the new `defaults_version` (`set_settings`).
// ui-production (K3, D-53) edited this file after ui-panels finished.

import { useTranslation } from 'react-i18next';
import { Sparkles } from 'lucide-react';
import { DEFAULTS_VERSION } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { cmdLabel } from '../../app/labels';
import type { Controller } from '../../store/controller';
import type { AppState } from '../../store/store';

/** Is the open design made with older generation defaults? */
export function hasOlderDefaults(s: Pick<AppState, 'design'>): boolean {
  const v = s.design?.settings.defaults_version;
  return typeof v === 'number' && v < DEFAULTS_VERSION;
}

/** Switch the design to the current generation defaults (one undo step). */
export function updateToCurrentDefaults(c: Controller): Promise<boolean> {
  if (typeof c.engine.upgradeDefaults === 'function') return c.applyEngineChange((e) => e.upgradeDefaults!());
  return c.setSettings({ defaults_version: DEFAULTS_VERSION }, cmdLabel('cmd.updateDefaults'));
}

export function DefaultsNotice() {
  const { t } = useTranslation();
  const c = useController();
  const older = useApp(hasOlderDefaults);
  if (!older) return null;
  return (
    <div className="k-defaults-notice" role="note" aria-label={t('defaultsUpdate.title')}>
      <div className="k-defaults-notice-text">
        <strong>{t('defaultsUpdate.title')}</strong>
        <span>{t('defaultsUpdate.body')}</span>
      </div>
      <button type="button" className="k-btn small" onClick={() => void updateToCurrentDefaults(c)}>
        <Sparkles size={14} aria-hidden /> {t('defaultsUpdate.update')}
      </button>
    </div>
  );
}
