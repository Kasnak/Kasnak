// The tool bar's pen button (IN-04 / IN-17): a click picks the pen group's current tool; a long
// press, a right click or → opens the group (pen, add / delete / convert point) beside it, like
// the Decorate button's menu. The button shows the chosen tool while the pen group is active.

import { useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import * as Menu from '@radix-ui/react-dropdown-menu';
import { useStore } from 'zustand';
import { DiamondMinus, DiamondPlus, PenTool, Spline, type LucideIcon } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { useShortcut } from '../app/useActions';
import { Tip } from '../components/common/controls';
import { choosePenTool, penMode, type PenMode } from './penMode';

const LONG_PRESS_MS = 450;

const ITEMS: { mode: PenMode; label: string; action: string; icon: LucideIcon }[] = [
  { mode: 'draw', label: 'tools.pen', action: 'tool.pen', icon: PenTool },
  { mode: 'add', label: 'draw.actions.addPoint', action: 'tool.addPoint', icon: DiamondPlus },
  { mode: 'delete', label: 'draw.actions.deletePoint', action: 'tool.deletePoint', icon: DiamondMinus },
  { mode: 'convert', label: 'draw.actions.convertPoint', action: 'tool.convertPoint', icon: Spline },
];

function Item({ item }: { item: (typeof ITEMS)[number] }) {
  const { t } = useTranslation();
  const shortcut = useShortcut(item.action);
  const Icon = item.icon;
  return (
    <Menu.RadioItem className="k-menu-item" value={item.mode}>
      <span className="k-menu-icon">
        <Icon size={15} aria-hidden />
      </span>
      <span className="k-menu-label">{t(item.label)}</span>
      {shortcut && <span className="k-menu-shortcut">{shortcut}</span>}
    </Menu.RadioItem>
  );
}

export function PenToolButton() {
  const { t } = useTranslation();
  const c = useController();
  const active = useApp((s) => s.tool === 'pen');
  const mode = useStore(penMode, (s) => s.mode);
  const [open, setOpen] = useState(false);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const longPress = useRef(false);
  const item = ITEMS.find((x) => x.mode === mode) ?? ITEMS[0];
  const shortcut = useShortcut(item.action);
  const Icon = item.icon;
  const stop = () => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
  };
  return (
    <Menu.Root open={open} onOpenChange={setOpen} modal={false}>
      <Tip label={`${t(item.label)} · ${t('draw.flyout.open')}`} shortcut={shortcut} side="right">
        <Menu.Trigger
          className={`k-icon-btn k-tool-btn${active ? ' active' : ''}`}
          aria-label={t(item.label)}
          aria-pressed={active}
          tabIndex={active ? 0 : -1}
          data-tool="pen"
          // The menu opens on a long press, a right click or →; a click (Enter, Space) picks the tool.
          // (Preventing the default keeps the menu's own trigger behaviour out.)
          onPointerDown={(e) => {
            e.preventDefault();
            longPress.current = false;
            stop();
            timer.current = setTimeout(() => {
              longPress.current = true;
              setOpen(true);
            }, LONG_PRESS_MS);
          }}
          onPointerUp={stop}
          onPointerLeave={stop}
          onContextMenu={(e) => {
            e.preventDefault();
            stop();
            setOpen(true);
          }}
          onKeyDown={(e) => {
            if (e.key === 'ArrowRight') setOpen(true);
            else if (e.key === 'Enter' || e.key === ' ') choosePenTool(c, mode);
            // ↑ / ↓ still move along the tool bar
            if (['ArrowRight', 'ArrowDown', 'Enter', ' '].includes(e.key)) e.preventDefault();
          }}
          onClick={() => {
            if (!longPress.current) choosePenTool(c, mode);
            longPress.current = false;
          }}
        >
          <Icon size={19} strokeWidth={1.8} />
        </Menu.Trigger>
      </Tip>
      <Menu.Portal>
        <Menu.Content className="k-menu" side="right" align="start" sideOffset={6} collisionPadding={8} aria-label={t('draw.flyout.title')}>
          <Menu.RadioGroup value={active ? mode : ''} onValueChange={(v) => choosePenTool(c, v as PenMode)}>
            {ITEMS.map((x) => (
              <Item key={x.mode} item={x} />
            ))}
          </Menu.RadioGroup>
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  );
}
