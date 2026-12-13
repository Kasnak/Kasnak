// The selection bar's Quick zone (owner: "Do I have to tell all by exploring?"): the next step for
// the selection without opening menus, in front of the decorations (functions/SelectionBar.tsx):
//   - stitch type: a chip with the type's icon and name ("Mixed" for several types); a click opens
//     a non-modal menu of the types every selected object takes (the properties panel's list), one
//     click sets it in one undo step;
//   - thread: a swatch opening the tool bar's thread popover (the selection and new objects);
//   - Edit points, Simplify, Duplicate: the registry's commands, shown only when enabled;
//   - More: the command palette scoped to the selection (only commands that work on it).
// Short of room, Edit points / Simplify / Duplicate give way first: they stay reachable in More.
// Settings › Canvas turns the zone off (host setting `ui.selbarQuick`, on by default).

import { useTranslation } from 'react-i18next';
import * as Menu from '@radix-ui/react-dropdown-menu';
import * as Popover from '@radix-ui/react-popover';
import { createStore, type StoreApi } from 'zustand/vanilla';
import { useStore } from 'zustand';
import { Check, ChevronDown, Command } from 'lucide-react';
import type { KObject, StitchKindName } from '@kasnak/engine-api';
import type { Action } from '../app/actions';
import type { AppState } from '../store/store';
import type { Controller } from '../store/controller';
import { useApp, useController } from '../app/context';
import { useActions } from '../app/useActions';
import { formatCombo } from '../app/actions';
import { cmdLabel } from '../app/labels';
import { availableStitchKinds, switchStitch } from '../lib/objects';
import { STITCH_ICONS } from '../components/panels/icons';
import { IconButton, SwitchRow, Tip } from '../components/common/controls';
import { ThreadPopover } from '../components/shell/ToolBar';
import { EMPTY_THREADS } from '../store/store';

export type QuickItem = 'stitch' | 'thread' | 'nodes' | 'simplify' | 'duplicate' | 'more';

/** The registry command behind each plain quick button. */
const ACTION_OF = { nodes: 'edit.reshape', simplify: 'shape.simplify', duplicate: 'edit.duplicate' } as const;
type ActionItem = keyof typeof ACTION_OF;
/** Quick buttons that move into More when the bar is short of room. */
export const QUICK_OVERFLOW: readonly QuickItem[] = ['nodes', 'simplify', 'duplicate'];

/** Stitch types every selected object takes (the properties panel's choice). */
export function commonStitchKinds(objects: KObject[], advanced: boolean): StitchKindName[] {
  const sets = objects.map((o) => new Set(availableStitchKinds(o, advanced)));
  return [...(sets[0] ?? [])].filter((k) => sets.every((s) => s.has(k)));
}

/** The Quick zone's buttons for a selection (none without one). */
export function quickItems(actions: Action[], s: AppState, objects: KObject[], advanced: boolean): QuickItem[] {
  if (!objects.length) return [];
  const out: QuickItem[] = [];
  if (commonStitchKinds(objects, advanced).length > 1) out.push('stitch');
  out.push('thread');
  for (const k of Object.keys(ACTION_OF) as ActionItem[]) {
    const a = actions.find((x) => x.id === ACTION_OF[k]);
    if (a && (!a.enabled || a.enabled(s))) out.push(k);
  }
  out.push('more');
  return out;
}

// ----- the setting (per app, like the function panel's store) -----

export const QUICK_ZONE_SETTING = 'ui.selbarQuick';
const prefs = new WeakMap<Controller, StoreApi<{ on: boolean }>>();

function prefStore(c: Controller): StoreApi<{ on: boolean }> {
  let s = prefs.get(c);
  if (!s) {
    const store = createStore<{ on: boolean }>()(() => ({ on: true }));
    void c.root.host
      .loadSetting<unknown>(QUICK_ZONE_SETTING)
      .then((v) => v === false && store.setState({ on: false }))
      .catch(() => undefined);
    prefs.set(c, (s = store));
  }
  return s;
}

export function useQuickZoneOn(): boolean {
  return useStore(prefStore(useController()), (s) => s.on);
}

export function setQuickZoneOn(c: Controller, on: boolean): void {
  prefStore(c).setState({ on });
  void c.root.host.saveSetting(QUICK_ZONE_SETTING, on).catch(() => undefined);
}

/** Settings › Canvas: the Quick zone on / off. */
export function QuickZoneSetting() {
  const { t } = useTranslation();
  const c = useController();
  const on = useQuickZoneOn();
  return (
    <>
      <h4 className="k-settings-heading">{t('quickbar.settings.title')}</h4>
      <SwitchRow label={t('quickbar.settings.quick')} checked={on} hint={t('quickbar.settings.quickHint')} onChange={(v) => setQuickZoneOn(c, v)} />
    </>
  );
}

// ----- the zone -----

const LABELS = { nodes: 'quickbar.editPoints', simplify: 'quickbar.simplify', duplicate: 'quickbar.duplicate' } as const;

export function QuickZone({ objects, items }: { objects: KObject[]; items: QuickItem[] }) {
  const { t } = useTranslation();
  const c = useController();
  const actions = useActions();
  const palette = useApp((s) => s.design?.palette ?? EMPTY_THREADS);
  const ids = objects.map((o) => o.id);
  const types = new Set(objects.map((o) => o.stitch.type));
  const cur = types.size === 1 ? objects[0].stitch.type : null;
  const typeName = cur ? t(`stitch.${cur}`) : t('quickbar.mixed');
  const threads = [...new Set(objects.map((o) => o.thread))];
  const thread = threads.length === 1 ? palette[threads[0]] : undefined;
  const threadName = thread ? `${threads[0] + 1}. ${thread.name}` : t('quickbar.threadMixed');
  // different threads: the swatch split between the first two
  const [a, b] = threads.map((i) => palette[i]?.color ?? 'transparent');
  const swatch = thread ? thread.color : `linear-gradient(135deg, ${a} 50%, ${b} 50%)`;

  return (
    <div className="k-selbar-quick" role="group" aria-label={t('quickbar.zone')}>
      {items.includes('stitch') && (
        <Menu.Root modal={false}>
          <Tip label={t('quickbar.stitch', { type: typeName })} side="top">
            <Menu.Trigger className="k-chip k-selbar-chip" aria-label={t('quickbar.stitch', { type: typeName })}>
              {cur && STITCH_ICONS[cur]}
              <span className="k-btn-label">{typeName}</span>
              <ChevronDown size={12} aria-hidden className="k-selbar-chev" />
            </Menu.Trigger>
          </Tip>
          <Menu.Portal>
            <Menu.Content className="k-menu k-selbar-menu" side="top" align="start" sideOffset={6} collisionPadding={8}>
              <Menu.RadioGroup
                value={cur ?? ''}
                onValueChange={(v) => {
                  const k = v as StitchKindName;
                  void c.updateObjects(ids, (o) => switchStitch(o, k), cmdLabel('cmd.stitchType', { type: `$t:stitch.${k}` }));
                }}
              >
                {commonStitchKinds(objects, c.engine.features.advancedStitches).map((k) => (
                  <Menu.RadioItem key={k} value={k} className="k-menu-item" title={t(`stitchHint.${k}`)}>
                    <span className="k-menu-icon">{STITCH_ICONS[k]}</span>
                    <span className="k-menu-label">{t(`stitch.${k}`)}</span>
                    <Menu.ItemIndicator className="k-menu-icon">
                      <Check size={14} aria-hidden />
                    </Menu.ItemIndicator>
                  </Menu.RadioItem>
                ))}
              </Menu.RadioGroup>
            </Menu.Content>
          </Menu.Portal>
        </Menu.Root>
      )}
      {items.includes('thread') && (
        <Popover.Root>
          <Tip label={t('quickbar.thread', { name: threadName })} side="top">
            <Popover.Trigger className="k-icon-btn small k-selbar-thread" aria-label={t('quickbar.thread', { name: threadName })}>
              <span className="k-swatch small" style={{ background: swatch }} aria-hidden />
            </Popover.Trigger>
          </Tip>
          <ThreadPopover selected={thread ? threads[0] : -1} side="top" align="start" />
        </Popover.Root>
      )}
      {(Object.keys(ACTION_OF) as ActionItem[])
        .filter((k) => items.includes(k))
        .map((k) => {
          const act = actions.find((x) => x.id === ACTION_OF[k]);
          const Icon = act?.icon;
          const key = act?.keys?.[0];
          return (
            <IconButton key={k} className="small" label={t(LABELS[k])} shortcut={key ? formatCombo(key) : undefined} tipSide="top" onClick={() => act?.run()}>
              {Icon && <Icon size={15} aria-hidden />}
            </IconButton>
          );
        })}
      {items.includes('more') && (
        <IconButton className="small" label={t('quickbar.more')} tipSide="top" onClick={() => c.openDialog({ kind: 'commandPalette', scope: 'selection' })}>
          <Command size={15} aria-hidden />
        </IconButton>
      )}
    </div>
  );
}
