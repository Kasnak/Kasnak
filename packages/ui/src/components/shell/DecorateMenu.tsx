// ui-fn (arrange/digitize), owner report 2026-10-27 ("I couldn't find Çelenk"): every decorating
// function in one place — the top-level "Süsle / Decorate" menu (between Shape and View) and the
// "Süsle" button of the left tool bar, which opens the same list as a small non-modal menu.
// Sections: linked copies · motifs, envelope, blend, guide / split lines, stamp · branching,
// redwork, appliqués · elements, frame, monogram · styles, lace. These entries are no longer in the
// Arrange menu (they appear once); the command palette and the shortcuts are unchanged.
//
// An item that works on the selection, picked with nothing selected, says "Select an object first"
// instead of looking like a dead end.

import { Fragment } from 'react';
import { useTranslation } from 'react-i18next';
import * as Menu from '@radix-ui/react-dropdown-menu';
import { Flower2 } from 'lucide-react';
import { useApp, useController } from '../../app/context';
import { formatCombo, type Action } from '../../app/actions';
import { useActions } from '../../app/useActions';
import { Tip } from '../common/controls';
import { togglePin } from './QuickStrip';

/** The menu's sections (ids an edition does not offer are left out). */
export const DECORATE_SECTIONS: string[][] = [
  ['arrange.mirrorSymmetry', 'arrange.wreath', 'arrange.array', 'arrange.removeDecoration', 'arrange.unlink', 'arrange.selectLinked'],
  ['edit.makeMotif', 'edit.makePattern', 'edit.envelope', 'edit.blendColours', 'tool.guideCurves', 'tool.splitLines', 'tool.stamp'],
  ['arrange.branch', 'arrange.redwork', 'arrange.unbranch', 'edit.batchApplique'],
  ['arrange.elements', 'arrange.addFrame', 'arrange.monogram', 'arrange.saveElement'],
  ['edit.styles', 'edit.laceMode'],
];

/** Every id of the Decorate menu (kept out of the Arrange menu). */
export const DECORATE_IDS: ReadonlySet<string> = new Set(DECORATE_SECTIONS.flat());

/** Items that act on the selected objects. */
export const NEEDS_SELECTION: ReadonlySet<string> = new Set([
  'arrange.mirrorSymmetry',
  'arrange.wreath',
  'arrange.array',
  'arrange.removeDecoration',
  'arrange.unlink',
  'arrange.selectLinked',
  'edit.makeMotif',
  'edit.makePattern',
  'edit.envelope',
  'edit.blendColours',
  'tool.guideCurves',
  'tool.splitLines',
  'arrange.branch',
  'arrange.redwork',
  'arrange.unbranch',
  'edit.batchApplique',
  'arrange.saveElement',
]);

/** The Decorate items, for a Radix dropdown menu's content. */
export function DecorateMenuItems({ actions }: { actions: Action[] }) {
  const { t } = useTranslation();
  const c = useController();
  const state = useApp((s) => s);
  const nothingSelected = state.selection.length === 0;
  const sections = DECORATE_SECTIONS.map((ids) => ids.map((id) => actions.find((a) => a.id === id)).filter((a): a is Action => !!a)).filter((s) => s.length > 0);
  return (
    <>
      {sections.map((items, i) => (
        <Fragment key={i}>
          {i > 0 && <Menu.Separator className="k-menu-sep" />}
          {items.map((a) => {
            const enabled = a.enabled ? a.enabled(state) : true;
            // nothing selected: explain instead of a disabled-looking item
            const explain = !enabled && nothingSelected && NEEDS_SELECTION.has(a.id);
            const Icon = a.icon;
            return (
              <Menu.Item
                key={a.id}
                className="k-menu-item"
                disabled={!enabled && !explain}
                data-needs-selection={explain || undefined}
                onSelect={() => {
                  if (explain) c.toast('info', t('menu.selectFirst'));
                  else a.run();
                }}
                // Right-click pins the command to the quick strip (CU-05), like the other menus.
                onContextMenu={(e) => {
                  e.preventDefault();
                  togglePin(c, a.id);
                }}
              >
                <span className="k-menu-icon">{Icon && <Icon size={15} aria-hidden />}</span>
                <span className="k-menu-label">{a.dynamicLabel ? a.dynamicLabel(state) : t(a.label)}</span>
                {a.keys?.[0] && <span className="k-menu-shortcut">{formatCombo(a.keys[0])}</span>}
              </Menu.Item>
            );
          })}
        </Fragment>
      ))}
    </>
  );
}

/** The tool bar's "Süsle" button: the same list in a small non-modal menu beside it. */
export function DecorateToolButton() {
  const { t } = useTranslation();
  const actions = useActions();
  return (
    <div className="k-tool-group k-decorate-group" role="group" aria-label={t('toolGroups.decorate')}>
      <Menu.Root modal={false}>
        <Tip label={t('menu.decorateTip')} side="right">
          <Menu.Trigger className="k-icon-btn k-tool-btn k-decorate-btn" aria-label={t('menu.decorate')} tabIndex={-1} data-tool="decorate">
            <Flower2 size={19} strokeWidth={1.8} />
          </Menu.Trigger>
        </Tip>
        <Menu.Portal>
          <Menu.Content className="k-menu k-decorate-menu" side="right" align="start" sideOffset={6} collisionPadding={8} aria-label={t('menu.decorate')}>
            <DecorateMenuItems actions={actions} />
          </Menu.Content>
        </Menu.Portal>
      </Menu.Root>
    </div>
  );
}
