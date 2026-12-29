// Quick strip (CU-05): the user's pinned commands as icon buttons in the top bar. Pin from the
// command palette (pin button / Alt+Enter), by right-clicking a menu item, from the shortcut list or
// with the strip's "+" picker; right-click a strip button to move or remove it.

import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import * as Popover from '@radix-ui/react-popover';
import * as CM from '@radix-ui/react-context-menu';
import { ChevronLeft, ChevronRight, Command, Pin, PinOff, Plus } from 'lucide-react';
import { useAppShallow, useController, useApp } from '../../app/context';
import { coarsePointer, openWithoutKeyboard } from '../../app/device';
import { useActions } from '../../app/useActions';
import { formatCombo, type Action } from '../../app/actions';
import { IconButton } from '../common/controls';
import { moveQuick, pinAction, setQuickStrip, unpinAction } from '../../shell/install';
import { MAX_QUICK } from '../../shell/prefs';
import { normText } from '../../shell/text';

export function QuickStrip() {
  const { t } = useTranslation();
  const c = useController();
  const actions = useActions();
  const ids = useApp((s) => s.quickStrip);
  const pinned = useMemo(() => ids.map((id) => actions.find((a) => a.id === id)).filter((a): a is Action => !!a), [ids, actions]);
  // Enabled state and dynamic labels of the pinned actions only (shallow-compared).
  const live = useAppShallow((s) => pinned.flatMap((a) => [a.enabled ? a.enabled(s) : true, a.dynamicLabel ? a.dynamicLabel(s) : '']));
  return (
    <div className="k-quick" role="toolbar" aria-label={t('shell.quick.title')}>
      {pinned.map((a, i) => {
        const Icon = a.icon ?? Command;
        const enabled = live[i * 2] as boolean;
        const label = (live[i * 2 + 1] as string) || t(a.label);
        return (
          <CM.Root key={a.id} modal={false}>
            <CM.Trigger asChild>
              <span className="k-quick-item">
                <IconButton label={label} shortcut={a.keys?.[0] ? formatCombo(a.keys[0]) : undefined} disabled={!enabled} onClick={() => a.run()}>
                  <Icon size={17} />
                </IconButton>
              </span>
            </CM.Trigger>
            <CM.Portal>
              <CM.Content className="k-menu" collisionPadding={8}>
                <CM.Item className="k-menu-item" disabled={i === 0} onSelect={() => moveQuick(c, a.id, -1)}>
                  <span className="k-menu-icon">
                    <ChevronLeft size={15} aria-hidden />
                  </span>
                  <span className="k-menu-label">{t('shell.quick.moveLeft')}</span>
                </CM.Item>
                <CM.Item className="k-menu-item" disabled={i === pinned.length - 1} onSelect={() => moveQuick(c, a.id, 1)}>
                  <span className="k-menu-icon">
                    <ChevronRight size={15} aria-hidden />
                  </span>
                  <span className="k-menu-label">{t('shell.quick.moveRight')}</span>
                </CM.Item>
                <CM.Separator className="k-menu-sep" />
                <CM.Item className="k-menu-item" onSelect={() => unpinAction(c, a.id)}>
                  <span className="k-menu-icon">
                    <PinOff size={15} aria-hidden />
                  </span>
                  <span className="k-menu-label">{t('shell.quick.unpin')}</span>
                </CM.Item>
              </CM.Content>
            </CM.Portal>
          </CM.Root>
        );
      })}
      <QuickPicker empty={pinned.length === 0} />
    </div>
  );
}

/** "+" button: search every command and pin / unpin it. */
function QuickPicker({ empty }: { empty: boolean }) {
  const { t } = useTranslation();
  const c = useController();
  const actions = useActions();
  const ids = useApp((s) => s.quickStrip);
  const [q, setQ] = useState('');
  const items = useMemo(() => {
    const words = normText(q).split(/\s+/).filter(Boolean);
    return actions
      .map((a) => ({ a, label: t(a.label), group: t(`menu.${a.group}`) }))
      .filter((x) => words.every((w) => normText(`${x.label} ${x.group}`).includes(w)))
      .slice(0, 60);
  }, [actions, q, t]);
  return (
    <Popover.Root onOpenChange={(o) => !o && setQ('')}>
      <Popover.Trigger asChild>
        <button type="button" className={`k-icon-btn k-quick-add${empty ? ' empty' : ''}`} aria-label={t('shell.quick.add')} title={empty ? t('shell.quick.empty') : t('shell.quick.add')}>
          <Plus size={15} aria-hidden />
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content className="k-popover k-quick-popover" align="start" sideOffset={6} collisionPadding={8} onOpenAutoFocus={openWithoutKeyboard}>
          <h4 className="k-popover-title">{t('shell.quick.title')}</h4>
          <p className="k-popover-hint k-key-words">{t('shell.quick.hint')}</p>
          <input className="k-input k-quick-search" autoFocus={!coarsePointer()} value={q} placeholder={t('shell.quick.search')} aria-label={t('shell.quick.search')} onChange={(e) => setQ(e.target.value)} />
          <ul className="k-quick-list" aria-label={t('shell.quick.title')}>
            {items.map(({ a, label, group }) => {
              const on = ids.includes(a.id);
              const Icon = a.icon ?? Command;
              return (
                <li key={a.id}>
                  <button
                    type="button"
                    className={`k-quick-row${on ? ' on' : ''}`}
                    aria-pressed={on}
                    disabled={!on && ids.length >= MAX_QUICK}
                    title={!on && ids.length >= MAX_QUICK ? t('shell.quick.full', { max: MAX_QUICK }) : undefined}
                    onClick={() => (on ? unpinAction(c, a.id) : pinAction(c, a.id))}
                  >
                    <Icon size={15} aria-hidden />
                    <span className="k-quick-row-label">{label}</span>
                    <span className="k-muted k-quick-row-group">{group}</span>
                    {on ? <Pin size={14} className="k-quick-pin on" aria-hidden /> : <Pin size={14} className="k-quick-pin" aria-hidden />}
                  </button>
                </li>
              );
            })}
          </ul>
          {ids.length > 0 && (
            <button type="button" className="k-btn small ghost k-quick-clear" onClick={() => setQuickStrip(c, [])}>
              {t('shell.quick.clear')}
            </button>
          )}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

/** Pin or unpin an action and say so (palette, menus). */
export function togglePin(c: ReturnType<typeof useController>, id: string): void {
  const s = c.store.getState();
  if (s.quickStrip.includes(id)) {
    unpinAction(c, id);
    return;
  }
  if (pinAction(c, id)) c.toast('success', c.t('shell.quick.pinned'));
  else c.toast('info', c.t('shell.quick.full', { max: MAX_QUICK }));
}
