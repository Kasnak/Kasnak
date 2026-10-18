// Right-click menu on the canvas (Radix context menu). Right-clicking an unselected object
// selects it first.

import { useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import * as CM from '@radix-ui/react-context-menu';
import type { Point } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { useActions } from '../app/useActions';
import { formatCombo } from '../app/actions';
import { Controller } from '../store/controller';

function MenuContent() {
  const { t } = useTranslation();
  const actions = useActions();
  // Mounted only while the menu is open, so subscribing to the whole state is cheap.
  const state = useApp((s) => s);
  const hasSel = state.selection.length > 0;
  const c = useController();
  // The active tool's own entries (Reshape: corner / curve, delete points…), read once on open.
  const [toolItems] = useState(() => c.activeTool?.menu?.() ?? []);
  const item = (id: string) => {
    const a = actions.find((x) => x.id === id);
    if (!a) return null;
    const enabled = a.enabled ? a.enabled(state) : true;
    const Icon = a.icon;
    return (
      <CM.Item key={id} className="k-menu-item" disabled={!enabled} onSelect={() => a.run()}>
        <span className="k-menu-icon">{Icon && <Icon size={15} aria-hidden />}</span>
        <span className="k-menu-label">{a.dynamicLabel ? a.dynamicLabel(state) : t(a.label)}</span>
        {a.keys?.[0] && <span className="k-menu-shortcut">{formatCombo(a.keys[0])}</span>}
      </CM.Item>
    );
  };
  return (
    <CM.Content className="k-menu" collisionPadding={8}>
      {toolItems.length > 0 && (
        <>
          {toolItems.map((it) => (
            <CM.Item key={it.id} className="k-menu-item" disabled={!it.enabled} onSelect={() => it.run()}>
              <span className="k-menu-icon" />
              <span className="k-menu-label">{t(it.label)}</span>
              {it.shortcut && <span className="k-menu-shortcut">{formatCombo(it.shortcut)}</span>}
            </CM.Item>
          ))}
          <CM.Separator className="k-menu-sep" />
        </>
      )}
      {hasSel ? (
        <>
          {item('edit.cut')}
          {item('edit.copy')}
          {item('edit.paste')}
          {item('edit.duplicate')}
          {item('edit.addBorder')}
          {item('edit.addHole')}
          {state.tool !== 'nodes' && item('edit.reshape')}
          {item('edit.delete')}
          <CM.Separator className="k-menu-sep" />
          <CM.Sub>
            <CM.SubTrigger className="k-menu-item">
              <span className="k-menu-icon" />
              <span className="k-menu-label">{t('menu.arrange')}</span>
              <span className="k-menu-shortcut">›</span>
            </CM.SubTrigger>
            <CM.Portal>
              <CM.SubContent className="k-menu" collisionPadding={8}>
                {['arrange.left', 'arrange.hcenter', 'arrange.right', 'arrange.top', 'arrange.vcenter', 'arrange.bottom', 'arrange.distributeH', 'arrange.distributeV'].map(item)}
              </CM.SubContent>
            </CM.Portal>
          </CM.Sub>
          {item('view.zoomSelection')}
        </>
      ) : (
        <>
          {item('edit.paste')}
          {item('edit.selectAll')}
          <CM.Separator className="k-menu-sep" />
          {item('view.fit')}
          {item('view.zoom100')}
          {item('view.grid')}
        </>
      )}
    </CM.Content>
  );
}

export function CanvasContextMenu({ children, toPointer }: { children: ReactNode; toPointer: (e: React.MouseEvent) => Point }) {
  const c = useController();
  return (
    <CM.Root modal={false}>
      <CM.Trigger
        asChild
        onContextMenu={(e) => {
          const s = c.store.getState();
          // Tools that use the right button (curve points): no menu.
          if (Controller.RIGHT_CLICK_TOOLS.has(s.tool)) {
            e.preventDefault();
            return;
          }
          if (s.tool !== 'select') return;
          const p = toPointer(e);
          void c
            .hitTest(p, 5 / s.view.zoom)
            .then((id) => {
              if (id && !c.store.getState().selection.includes(id)) c.select([id]);
            });
        }}
      >
        {children}
      </CM.Trigger>
      <CM.Portal>
        <MenuContent />
      </CM.Portal>
    </CM.Root>
  );
}
