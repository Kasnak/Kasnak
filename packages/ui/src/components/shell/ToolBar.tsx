// Left tool bar: tools grouped by purpose, image import, and the active thread swatch.

import { Fragment } from 'react';
import { useTranslation } from 'react-i18next';
import * as Popover from '@radix-ui/react-popover';
import { ImagePlus, Plus } from 'lucide-react';
import { useApp, useController } from '../../app/context';
import { TOOL_ICONS } from '../../app/actions';
import { useShortcut } from '../../app/useActions';
import { EMPTY_THREADS, type ToolId } from '../../store/store';
import { IconButton, Tip } from '../common/controls';
import { contrastText } from '../../lib/color';
import { cmdLabel } from '../../app/labels';
// ui-elements (K4): element library and monogram designer buttons in the lettering group
import { ElementsToolButtons } from '../../elements/ToolButtons';
import { openAutoDigitize } from '../panels/AutoDigitizePanel'; // ui-fn (arrange/digitize)
import { DecorateToolButton } from './DecorateMenu'; // ui-fn (arrange/digitize)
import { PenToolButton } from '../../draw/PenToolButton';

/** Tool groups, top to bottom: select / edit · shapes · lines & satin · fills · lettering · special. */
const GROUPS: { id: string; tools: ToolId[] }[] = [
  { id: 'select', tools: ['select', 'nodes', 'knife', 'hand', 'measure', 'eyedropper'] },
  { id: 'shapes', tools: ['rect', 'ellipse', 'ring', 'polygon', 'star'] },
  { id: 'lines', tools: ['line', 'pen', 'freehand', 'satin', 'column', 'openShape'] },
  { id: 'fills', tools: ['closedShape', 'hole', 'angleLines', 'region'] },
  { id: 'lettering', tools: ['text'] },
  { id: 'special', tools: ['manual', 'applique'] },
];

/** One tool button: its tooltip shows the effective (user-rebindable) shortcut (CU-03). */
function ToolButton({ id, active, onClick }: { id: ToolId; active: boolean; onClick: () => void }) {
  const { t } = useTranslation();
  const shortcut = useShortcut(`tool.${id}`);
  const Icon = TOOL_ICONS[id];
  return (
    <IconButton
      label={t(`tools.${id}`)}
      tipLabel={id === 'nodes' ? t('tools.nodesTip') : undefined}
      shortcut={shortcut}
      active={active}
      tabIndex={active ? 0 : -1}
      tipSide="right"
      className="k-tool-btn"
      data-tool={id}
      onClick={onClick}
    >
      <Icon size={19} strokeWidth={1.8} />
    </IconButton>
  );
}

export function ToolBar() {
  const { t } = useTranslation();
  const c = useController();
  const tool = useApp((s) => s.tool);
  const hasBackdrop = useApp((s) => !!s.design?.backdrop);
  const shown = (id: ToolId) =>
    (id !== 'applique' || c.engine.features.advancedStitches) &&
    (id !== 'region' || (c.regionSupported && (hasBackdrop || tool === 'region'))) &&
    // K1: the knife needs the engine's geometry operations
    (id !== 'knife' || !!c.engine.geometry);
  return (
    <aside className="k-toolbar" aria-label={t('tools.title')}>
      <div
        className="k-toolbar-tools"
        role="toolbar"
        aria-orientation="vertical"
        aria-label={t('tools.title')}
        onKeyDown={(e) => {
          // One Tab stop; arrows / Home / End move between the tools (UX F29).
          const keys = ['ArrowDown', 'ArrowUp', 'Home', 'End'];
          if (!keys.includes(e.key)) return;
          const btns = [...e.currentTarget.querySelectorAll<HTMLButtonElement>('button.k-tool-btn')];
          const i = btns.indexOf(document.activeElement as HTMLButtonElement);
          if (i < 0) return;
          e.preventDefault();
          e.stopPropagation();
          const n = btns.length;
          const next = e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : (i + (e.key === 'ArrowDown' ? 1 : -1) + n) % n;
          btns.forEach((b, j) => (b.tabIndex = j === next ? 0 : -1));
          btns[next].focus();
        }}
      >
        {GROUPS.map((g) => (
          <Fragment key={g.id}>
            <div className="k-tool-group" role="group" aria-label={t(`toolGroups.${g.id}`)}>
              {g.tools.filter(shown).map((id) =>
                // wave Z: the pen button carries the point tools (long-press / right-click)
                id === 'pen' ? <PenToolButton key={id} /> : <ToolButton key={id} id={id} active={tool === id} onClick={() => c.setTool(id)} />,
              )}
              {/* ui-elements (K4) */}
              {g.id === 'lettering' && <ElementsToolButtons />}
              {g.id === 'fills' && c.engine.features.autoDigitize && (
                <IconButton label={t('menu.importImage')} tipSide="right" className="k-tool-btn" tabIndex={-1} onClick={() => openAutoDigitize(c)}>
                  <ImagePlus size={19} strokeWidth={1.8} />
                </IconButton>
              )}
            </div>
            {/* ui-fn (arrange/digitize), owner report 2026-10-27: every decorating function, near the top */}
            {g.id === 'select' && <DecorateToolButton />}
          </Fragment>
        ))}
      </div>
      <ThreadSwatch />
    </aside>
  );
}

/** The thread new objects get; click to pick another palette thread (or recolor the selection). */
function ThreadSwatch() {
  const { t } = useTranslation();
  const c = useController();
  const palette = useApp((s) => s.design?.palette ?? EMPTY_THREADS);
  const active = useApp((s) => s.activeThread);
  const selection = useApp((s) => s.selection);
  const thread = palette[active];
  if (!thread) return null;
  return (
    <Popover.Root>
      <Tip label={t('palette.activeTip', { name: thread.name })} side="right">
        <Popover.Trigger className="k-thread-swatch" aria-label={t('palette.activeTip', { name: thread.name })}>
          <span className="k-thread-swatch-color" style={{ background: thread.color, color: contrastText(thread.color) }}>
            {active + 1}
          </span>
        </Popover.Trigger>
      </Tip>
      <Popover.Portal>
        <Popover.Content className="k-popover k-palette-popover" side="right" align="end" sideOffset={8} collisionPadding={8}>
          <h4 className="k-popover-title">{t('palette.title')}</h4>
          <p className="k-popover-hint">{selection.length ? t('palette.applyHint') : t('palette.newHint')}</p>
          <div className="k-swatch-grid">
            {palette.map((th, i) => (
              <Popover.Close asChild key={i}>
                <button
                  type="button"
                  className={`k-swatch${i === active ? ' selected' : ''}`}
                  style={{ background: th.color }}
                  title={`${i + 1}. ${th.name}${th.code ? ` (${th.code})` : ''}`}
                  aria-label={`${i + 1}. ${th.name}`}
                  onClick={() => {
                    c.store.setState({ activeThread: i });
                    if (selection.length) void c.updateObjects(selection, (o) => ({ ...o, thread: i }), cmdLabel('cmd.thread'));
                  }}
                />
              </Popover.Close>
            ))}
            <Popover.Close asChild>
              <button
                type="button"
                className="k-swatch add"
                aria-label={t('palette.add')}
                title={t('palette.add')}
                onClick={() => {
                  c.select([]);
                  c.store.setState({ focusField: 'palette' });
                }}
              >
                <Plus size={14} />
              </button>
            </Popover.Close>
          </div>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
