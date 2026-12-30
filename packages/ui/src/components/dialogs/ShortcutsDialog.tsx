// Keyboard shortcuts ("?"): every command of the registry with its keys, searchable; Customise turns
// it into the shortcut editor (CU-03): click a key to record a new one, add a second one, remove,
// reset one or all, export / import JSON. Conflicts are shown and resolved explicitly ("use it here
// instead"); keys the canvas or the tab bar use are refused with the reason, so no binding is dead.

import { useMemo, useState, type KeyboardEvent as RKeyboardEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { Pin, Plus, RotateCcw, Search, TriangleAlert, X } from 'lucide-react';
import { useApp, useController } from '../../app/context';
import { useActions, useDefaultActions } from '../../app/useActions';
import { eventCombo, formatCombo, tabCombos, type Action, type ActionGroup } from '../../app/actions';
import { Modal } from '../common/Modal';
import {
  assignShortcut,
  browserKeeps,
  clearShortcut,
  conflictFor,
  exportShortcuts,
  findConflicts,
  importShortcuts,
  isModifierKey,
  normalizeOverrides,
  reservedReason,
  resetShortcut,
} from '../../shell/shortcuts';
import { EMPTY_OVERRIDES } from '../../shell/prefs';
import { setShortcutOverrides } from '../../shell/install';
import { normText } from '../../shell/text';
import { errorMessage } from '../../lib/format';
import { togglePin } from '../shell/QuickStrip';

const GROUPS: ActionGroup[] = ['file', 'edit', 'arrange', 'shape', 'view', 'tools', 'help'];

interface Recording {
  actionId: string;
  mode: 'replace' | 'add';
  /** A key that needs a decision (conflict) or was refused (reason). */
  pending?: { combo: string; other?: Action; reason?: string };
}

export function ShortcutsDialog({ onClose, edit: startEdit }: { onClose: () => void; edit?: boolean }) {
  const { t } = useTranslation();
  const c = useController();
  const actions = useActions();
  const defaults = useDefaultActions();
  const overrides = useApp((s) => s.shortcutOverrides);
  const quick = useApp((s) => s.quickStrip);
  const [edit, setEdit] = useState(!!startEdit);
  const [q, setQ] = useState('');
  const [rec, setRec] = useState<Recording | null>(null);
  const web = c.engine.platform === 'web';
  const opts = { web, tabs: c.tabsSupported };
  const conflicts = useMemo(() => findConflicts(actions), [actions]);

  const shown = useMemo(() => {
    const words = normText(q).split(/\s+/).filter(Boolean);
    return actions.filter((a) => {
      if (!edit && !a.keys?.length) return false;
      if (!words.length) return true;
      const hay = normText(`${t(a.label)} ${t(`menu.${a.group}`)} ${(a.keys ?? []).map(formatCombo).join(' ')} ${(a.keys ?? []).join(' ')}`);
      return words.every((w) => hay.includes(w));
    });
  }, [actions, q, edit, t]);

  const commit = (next: typeof overrides) => setShortcutOverrides(c, normalizeOverrides(next, defaults));

  const onRecordKey = (e: RKeyboardEvent<HTMLElement>, r: Recording) => {
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Escape') {
      setRec(null);
      return;
    }
    if (isModifierKey(e.key)) return;
    const combo = eventCombo(e.nativeEvent);
    const reason = reservedReason(combo, opts);
    if (reason) {
      setRec({ ...r, pending: { combo, reason } });
      return;
    }
    const other = conflictFor(actions, r.actionId, combo);
    if (other) {
      setRec({ ...r, pending: { combo, other } });
      return;
    }
    commit(assignShortcut(overrides, actions, r.actionId, combo, r.mode));
    setRec(null);
  };

  const exportFile = async () => {
    const data = new TextEncoder().encode(exportShortcuts(overrides));
    const saved = await c.root.host
      .saveFile({ title: t('shell.keys.exportFile'), defaultName: 'kasnak-shortcuts.json', filters: [{ name: t('shell.keys.fileFilter'), extensions: ['json'] }], data })
      .catch((e) => c.toast('error', t('errors.export', { message: errorMessage(e) })));
    if (saved) c.toast('success', t('shell.keys.exported'));
  };
  const importFile = async () => {
    const f = await c.root.host.openFile({ title: t('shell.keys.importFile'), filters: [{ name: t('shell.keys.fileFilter'), extensions: ['json'] }] }).catch(() => null);
    if (!f) return;
    const res = importShortcuts(new TextDecoder().decode(f.bytes), new Set(defaults.map((a) => a.id)), opts);
    if (!res) {
      c.toast('error', t('shell.keys.importFailed'));
      return;
    }
    commit(res.overrides);
    c.toast('success', res.unknown.length ? t('shell.keys.importedSkipped', { count: res.unknown.length }) : t('shell.keys.imported'));
  };

  const extra: [string, string][] = [
    ['shortcuts.pan', t('shortcuts.panKeys')],
    ['shortcuts.zoom', t('shortcuts.zoomKeys')],
    ['shortcuts.nudge', t('shortcuts.nudgeKeys')],
    ['shortcuts.constrain', 'Shift'],
    ['shortcuts.finishPath', t('shortcuts.finishKeys')],
    ['shortcuts.cancel', 'Esc'],
    ...(c.tabsSupported ? ([['shortcuts.gotoTab', t('shortcuts.gotoTabKeys', { mod: formatCombo(tabCombos(web).goto) })]] as [string, string][]) : []),
  ];

  return (
    <Modal
      open
      onClose={onClose}
      locked={!!rec}
      title={t('help.shortcuts')}
      size="lg"
      className="k-keys-dialog"
      footer={
        edit ? (
          <>
            <button type="button" className="k-btn ghost" onClick={() => void importFile()}>
              {t('shell.keys.importFile')}
            </button>
            <button type="button" className="k-btn ghost" onClick={() => void exportFile()} disabled={Object.keys(overrides).length === 0}>
              {t('shell.keys.exportFile')}
            </button>
            <button
              type="button"
              className="k-btn ghost danger"
              disabled={Object.keys(overrides).length === 0}
              onClick={() => {
                setShortcutOverrides(c, EMPTY_OVERRIDES);
                c.toast('info', t('shell.keys.resetAllDone'));
              }}
            >
              {t('shell.keys.resetAll')}
            </button>
            <span className="k-grow" />
            <button type="button" className="k-btn primary" onClick={() => setEdit(false)}>
              {t('shell.keys.done')}
            </button>
          </>
        ) : undefined
      }
    >
      <div className="k-keys-top">
        <label className="k-keys-search">
          <Search size={14} aria-hidden />
          <input className="k-input" value={q} placeholder={t('shell.keys.search')} aria-label={t('shell.keys.search')} onChange={(e) => setQ(e.target.value)} />
        </label>
        {!edit && (
          <button type="button" className="k-btn small" onClick={() => setEdit(true)}>
            {t('shell.keys.edit')}
          </button>
        )}
      </div>
      {edit && <p className="k-keys-hint">{t('shell.keys.editHint')}</p>}
      {edit && conflicts.size > 0 && (
        <p className="k-keys-warning" role="status">
          <TriangleAlert size={14} aria-hidden /> {t('shell.keys.conflictsLeft', { count: conflicts.size })}
        </p>
      )}
      <div className={edit ? 'k-keys-list' : 'k-shortcuts'}>
        {GROUPS.map((g) => {
          const list = shown.filter((a) => a.group === g);
          if (!list.length) return null;
          return (
            <div key={g} className="k-shortcut-group">
              <h4>{t(`menu.${g}`)}</h4>
              <dl>
                {list.map((a) =>
                  edit ? (
                    <EditRow
                      key={a.id}
                      action={a}
                      changed={Object.prototype.hasOwnProperty.call(overrides, a.id)}
                      conflicted={(a.keys ?? []).some((k) => conflicts.has(k))}
                      pinned={quick.includes(a.id)}
                      recording={rec?.actionId === a.id ? rec : null}
                      web={web}
                      onRecord={(mode) => setRec({ actionId: a.id, mode })}
                      onKey={onRecordKey}
                      onCancel={() => setRec(null)}
                      onTakeOver={(combo) => {
                        commit(assignShortcut(overrides, actions, a.id, combo, rec?.mode ?? 'replace'));
                        setRec(null);
                      }}
                      onRemove={() => commit(clearShortcut(overrides, a.id))}
                      onReset={() => commit(resetShortcut(overrides, a.id))}
                      onPin={() => togglePin(c, a.id)}
                    />
                  ) : (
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
                  ),
                )}
              </dl>
            </div>
          );
        })}
        {!q && (
          <div className="k-shortcut-group">
            <h4>{edit ? t('shell.keys.canvasKeys') : t('shortcuts.canvas')}</h4>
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
        )}
      </div>
    </Modal>
  );
}

function EditRow(p: {
  action: Action;
  changed: boolean;
  conflicted: boolean;
  pinned: boolean;
  recording: Recording | null;
  web: boolean;
  onRecord: (mode: 'replace' | 'add') => void;
  onKey: (e: RKeyboardEvent<HTMLElement>, r: Recording) => void;
  onCancel: () => void;
  onTakeOver: (combo: string) => void;
  onRemove: () => void;
  onReset: () => void;
  onPin: () => void;
}) {
  const { t } = useTranslation();
  const a = p.action;
  const name = t(a.label);
  const keys = a.keys ?? [];
  const r = p.recording;
  return (
    <div className={`k-keys-row${p.conflicted ? ' conflict' : ''}${r ? ' recording' : ''}`}>
      <dt>
        {name}
        {p.changed && <span className="k-keys-changed">{t('shell.keys.changed')}</span>}
      </dt>
      <dd>
        {r ? (
          <button
            type="button"
            className="k-keys-recorder"
            autoFocus
            aria-label={t('shell.keys.record')}
            onKeyDown={(e) => p.onKey(e, r)}
            onBlur={() => !r.pending && p.onCancel()}
          >
            {t('shell.keys.record')} <span className="k-muted">{t('shell.keys.recordHint')}</span>
          </button>
        ) : (
          <>
            {keys.length === 0 && (
              <button type="button" className="k-keys-chip none" aria-label={t('shell.keys.change', { action: name })} onClick={() => p.onRecord('replace')}>
                {t('shell.keys.none')}
              </button>
            )}
            {keys.map((k) => (
              <button key={k} type="button" className={`k-keys-chip${p.web && browserKeeps(k) ? ' risky' : ''}`} aria-label={`${t('shell.keys.change', { action: name })}: ${formatCombo(k)}`} title={p.web && browserKeeps(k) ? t('shell.keys.browser', { keys: formatCombo(k) }) : undefined} onClick={() => p.onRecord('replace')}>
                {formatCombo(k)}
              </button>
            ))}
            {keys.length > 0 && keys.length < 3 && (
              <button type="button" className="k-icon-btn small" aria-label={t('shell.keys.add')} title={t('shell.keys.add')} onClick={() => p.onRecord('add')}>
                <Plus size={13} />
              </button>
            )}
            {keys.length > 0 && (
              <button type="button" className="k-icon-btn small" aria-label={t('shell.keys.remove', { action: name })} title={t('shell.keys.remove', { action: name })} onClick={p.onRemove}>
                <X size={13} />
              </button>
            )}
            {p.changed && (
              <button type="button" className="k-icon-btn small" aria-label={t('shell.keys.reset', { action: name })} title={t('shell.keys.reset', { action: name })} onClick={p.onReset}>
                <RotateCcw size={13} />
              </button>
            )}
            <button
              type="button"
              className={`k-icon-btn small k-keys-pin${p.pinned ? ' active' : ''}`}
              aria-pressed={p.pinned}
              aria-label={p.pinned ? t('shell.quick.unpin') : t('shell.quick.pin')}
              title={p.pinned ? t('shell.quick.unpin') : t('shell.quick.pin')}
              onClick={p.onPin}
            >
              <Pin size={13} />
            </button>
          </>
        )}
      </dd>
      {r?.pending && (
        <div className="k-keys-pending" role="alert">
          {r.pending.reason ? (
            <span>
              <kbd className="k-kbd">{formatCombo(r.pending.combo)}</kbd> {t(r.pending.reason)}
            </span>
          ) : (
            <>
              <span>{t('shell.keys.conflict', { keys: formatCombo(r.pending.combo), action: r.pending.other ? t(r.pending.other.label) : '' })}</span>
              <button type="button" className="k-btn small primary" onClick={() => p.onTakeOver(r.pending!.combo)}>
                {t('shell.keys.replace')}
              </button>
            </>
          )}
          <button type="button" className="k-btn small ghost" onClick={p.onCancel}>
            {t('common.cancel')}
          </button>
        </div>
      )}
    </div>
  );
}
