// Left tool bar: tools grouped by purpose, image import, and the active thread swatch.

import { Fragment, useState, type KeyboardEvent, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import * as Popover from '@radix-ui/react-popover';
import { ImagePlus, Plus } from 'lucide-react';
import { useApp, useController } from '../../app/context';
import { TOOL_ICONS } from '../../app/actions';
import { useUiStyle } from '../../app/device';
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
import { BRUSH_TOOLS } from '../../brushes/tools';

/** Tool groups, top to bottom: select / edit · shapes · lines & satin · fills · lettering · special. */
const GROUPS: { id: string; tools: ToolId[] }[] = [
  { id: 'select', tools: ['select', 'nodes', 'knife', 'shapeBuilder', 'hand', 'measure', 'eyedropper', 'comment'] },
  { id: 'shapes', tools: ['rect', 'ellipse', 'ring', 'polygon', 'star'] },
  { id: 'lines', tools: ['line', 'pen', 'freehand', 'fillBrush', 'smoothBrush', 'pathEraser', 'joinBrush', 'satin', 'column', 'openShape'] },
  { id: 'fills', tools: ['closedShape', 'hole', 'angleLines', 'region'] },
  { id: 'lettering', tools: ['text'] },
  { id: 'special', tools: ['manual', 'applique'] },
];

/** One Tab stop; arrows / Home / End move between the buttons (UX F29). */
function roveButtons(e: KeyboardEvent<HTMLElement>, selector: string) {
  const keys = ['ArrowDown', 'ArrowUp', 'ArrowLeft', 'ArrowRight', 'Home', 'End'];
  if (!keys.includes(e.key)) return;
  const btns = [...e.currentTarget.querySelectorAll<HTMLButtonElement>(selector)];
  const i = btns.indexOf(document.activeElement as HTMLButtonElement);
  if (i < 0) return;
  e.preventDefault();
  e.stopPropagation();
  const n = btns.length;
  const step = e.key === 'ArrowDown' || e.key === 'ArrowRight' ? 1 : -1;
  const next = e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : (i + step + n) % n;
  btns.forEach((b, j) => (b.tabIndex = j === next ? 0 : -1));
  btns[next].focus();
}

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
  const uiStyle = useUiStyle();
  const phone = useApp((s) => s.phone);
  const hasBackdrop = useApp((s) => !!s.design?.backdrop);
  const shown = (id: ToolId) =>
    (id !== 'applique' || c.engine.features.advancedStitches) &&
    (id !== 'region' || (c.regionSupported && (hasBackdrop || tool === 'region'))) &&
    // K1: the knife needs the engine's geometry operations
    ((id !== 'knife' && id !== 'shapeBuilder') || !!c.engine.geometry) &&
    (!BRUSH_TOOLS.has(id) || !!c.engine.geometry);
  return (
    <aside className="k-toolbar" aria-label={t('tools.title')}>
      <div
        className="k-toolbar-tools"
        role="toolbar"
        aria-orientation={phone === 'portrait' ? 'horizontal' : 'vertical'}
        aria-label={t('tools.title')}
        onKeyDown={(e) => roveButtons(e, uiStyle === 'guided' ? 'button.k-gtab, button.k-decorate-btn' : 'button.k-tool-btn')}
      >
        {GROUPS.map((g, i) => {
          const tools = g.tools.filter(shown);
          const buttons = (
            <>
              {tools.map((id) =>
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
            </>
          );
          return (
            <Fragment key={g.id}>
              {/* D-69: the guided style shows one labelled tab per group; its tools open beside it */}
              {uiStyle === 'guided' ? (
                <GroupTab id={g.id} tools={tools} first={i === 0 && !GROUPS.some((x) => x.tools.includes(tool))}>
                  {buttons}
                </GroupTab>
              ) : (
                <div className="k-tool-group" role="group" aria-label={t(`toolGroups.${g.id}`)}>
                  {buttons}
                </div>
              )}
              {/* ui-fn (arrange/digitize), owner report 2026-10-27: every decorating function, near the top */}
              {g.id === 'select' && <DecorateToolButton />}
            </Fragment>
          );
        })}
      </div>
      <ThreadSwatch />
    </aside>
  );
}

/** D-69 guided style: a labelled tab for one tool group; its tools open in a non-modal popover beside it. */
function GroupTab({ id, tools, first, children }: { id: string; tools: ToolId[]; first: boolean; children: ReactNode }) {
  const { t } = useTranslation();
  const tool = useApp((s) => s.tool);
  const phone = useApp((s) => s.phone);
  const [open, setOpen] = useState(false);
  const activeIn = tools.includes(tool);
  const Icon = TOOL_ICONS[activeIn ? tool : (tools[0] ?? 'select')];
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger className={`k-gtab${activeIn ? ' active' : ''}`} aria-label={t(`toolGroups.${id}`)} tabIndex={activeIn || first ? 0 : -1} data-group={id}>
        <Icon size={22} strokeWidth={1.8} aria-hidden />
        <span className="k-gtab-label" aria-hidden>
          {t(`toolGroupsShort.${id}`)}
        </span>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          className="k-popover k-gtab-pop"
          side={phone === 'portrait' ? 'top' : 'right'}
          align="start"
          sideOffset={10}
          collisionPadding={8}
          onOpenAutoFocus={(e) => {
            // focus the group's current tool, else its first
            e.preventDefault();
            const box = e.currentTarget as HTMLElement;
            const btn = box.querySelector<HTMLButtonElement>('button.k-tool-btn[aria-pressed="true"]') ?? box.querySelector<HTMLButtonElement>('button.k-tool-btn');
            if (btn) {
              btn.tabIndex = 0;
              btn.focus();
            }
          }}
        >
          <h4 className="k-popover-title">{t(`toolGroups.${id}`)}</h4>
          <div
            className="k-gtab-tools"
            role="group"
            aria-label={t(`toolGroups.${id}`)}
            onKeyDown={(e) => roveButtons(e, 'button.k-tool-btn')}
            // a picked tool closes the popover, also one picked in a button's own menu
            onClick={(e) => {
              if ((e.target as Element).closest('button.k-tool-btn:not([aria-haspopup]), [data-tool="pen"][aria-expanded="false"], [role="menuitemradio"]')) setOpen(false);
            }}
          >
            {children}
          </div>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

/** The thread new objects get; click to pick another palette thread (or recolor the selection). */
function ThreadSwatch() {
  const { t } = useTranslation();
  const palette = useApp((s) => s.design?.palette ?? EMPTY_THREADS);
  const active = useApp((s) => s.activeThread);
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
      <ThreadPopover selected={active} side="right" align="end" />
    </Popover.Root>
  );
}

/**
 * The thread popover's body (inside a `Popover.Root`): a click uses the thread for the selection and
 * new objects. Shared by the tool bar's swatch and the selection bar's Quick zone.
 */
export function ThreadPopover({ selected, side, align }: { selected: number; side: 'top' | 'right'; align: 'start' | 'end' }) {
  const { t } = useTranslation();
  const c = useController();
  const palette = useApp((s) => s.design?.palette ?? EMPTY_THREADS);
  const selection = useApp((s) => s.selection);
  return (
    <Popover.Portal>
      <Popover.Content className="k-popover k-palette-popover" side={side} align={align} sideOffset={8} collisionPadding={8}>
        <h4 className="k-popover-title">{t('palette.title')}</h4>
        <p className="k-popover-hint">{selection.length ? t('palette.applyHint') : t('palette.newHint')}</p>
        <div className="k-swatch-grid">
          {palette.map((th, i) => (
            <Popover.Close asChild key={i}>
              <button
                type="button"
                className={`k-swatch${i === selected ? ' selected' : ''}`}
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
  );
}
