// Right-click menu on the canvas (Radix context menu). Right-clicking an unselected object, or holding
// a finger on it, selects it first.

import { useRef, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import * as CM from '@radix-ui/react-context-menu';
import type { Point } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { useActions } from '../app/useActions';
import { formatCombo } from '../app/actions';
import { Controller } from '../store/controller';
import { DECOR_MENU_IDS } from '../decor/actions'; // ui-decor (K5)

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
  // ui-arrange (K1): a submenu of registry actions (missing ones — e.g. shaping without engine geometry — are left out).
  const sub = (label: string, ids: (string | '-')[]) => {
    const present = ids.filter((id) => id === '-' || actions.some((a) => a.id === id));
    if (!present.some((id) => id !== '-')) return null;
    return (
      <CM.Sub>
        <CM.SubTrigger className="k-menu-item">
          <span className="k-menu-icon" />
          <span className="k-menu-label">{t(label)}</span>
          <span className="k-menu-shortcut">›</span>
        </CM.SubTrigger>
        <CM.Portal>
          <CM.SubContent className="k-menu" collisionPadding={8}>
            {present.map((id, i) => (id === '-' ? <CM.Separator key={`s${i}`} className="k-menu-sep" /> : item(id)))}
          </CM.SubContent>
        </CM.Portal>
      </CM.Sub>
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
          {/* ui-lettering (K4): letters (text), envelope, guide */}
          {state.selection.length === 1 && state.design?.objects.some((o) => o.id === state.selection[0] && o.shape.type === 'text') && item('edit.adjustLetters')}
          {state.tool !== 'envelope' && item('edit.envelope')}
          {/* D-118: stitches from a machine file */}
          {state.design?.objects.some((o) => state.selection.includes(o.id) && o.stitch.type === 'imported') && item('shape.convertStitches')}
          {item('edit.toggleGuide')}
          {item('edit.delete')}
          <CM.Separator className="k-menu-sep" />
          {/* ui-arrange (K1): groups, shaping, sewing order, select same, stitch settings */}
          {item('arrange.group')}
          {item('arrange.ungroup')}
          {sub('arr.menu.shape', ['shape.weld', 'shape.subtract', 'shape.subtractBack', 'shape.intersect', 'shape.divide', 'shape.combine', 'shape.breakApart', 'shape.breakColumns', '-', 'shape.outline', 'shape.knockdown', '-', 'shape.closeStraight', 'shape.closeSmooth', 'shape.simplify', 'shape.removeHoles', 'shape.fillHoles'])}
          {sub('arr.menu.order', ['arrange.orderForward', 'arrange.orderBackward', 'arrange.orderStart', 'arrange.orderEnd', '-', 'arrange.blockForward', 'arrange.blockBackward', 'arrange.blockStart', 'arrange.blockEnd', '-', 'arrange.clickOrder'])}
          {sub('arr.menu.selectSame', ['edit.selectSameThread', 'edit.selectSameStitch', 'edit.selectSameSize'])}
          {/* ui-decor (K5): linked copies, branching, fill tools, motif, appliqué batching, styles */}
          {sub('decor.multi.title', DECOR_MENU_IDS)}
          {item('edit.copySettings')}
          {/* ui-production (K3): SQ-13, CU-08 */}
          {item('edit.reverseDirection')}
          {item('edit.useAsDefault')}
          {item('edit.pasteSettings')}
          {item('edit.hideUnselected')}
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
                {/* ui-arrange (K1) */}
                <CM.Separator className="k-menu-sep" />
                {['arrange.sameWidth', 'arrange.sameHeight', 'arrange.sameSize'].map(item)}
              </CM.SubContent>
            </CM.Portal>
          </CM.Sub>
          {item('view.zoomSelection')}
          {item('view.soloThread')}
        </>
      ) : (
        <>
          {item('edit.paste')}
          {/* ui-arrange (K1) */}
          {state.arrangeDoc.clickOrder ? item('arrange.clickOrderCancel') : null}
          {item('edit.selectAll')}
          {state.design?.objects.some((o) => !o.visible) ? item('edit.showAll') : null}
          {state.design?.objects.some((o) => o.locked) ? item('edit.unlockAll') : null}
          {state.arrangeDoc.colorSolo ? item('view.soloOff') : null}
          <CM.Separator className="k-menu-sep" />
          {item('view.fit')}
          {item('view.zoom100')}
          {item('view.grid')}
        </>
      )}
    </CM.Content>
  );
}

/**
 * A field in the bars on the canvas has the system's own menu (copy, paste). A tap on one asks for a menu too, where it
 * selects the text. Only Radix reads this mark, so the event itself still reaches the field.
 */
const spareField = (e: React.SyntheticEvent) => {
  const field = !!(e.target as Element).closest('input, textarea');
  if (field) e.defaultPrevented = true;
  return field;
};

export function CanvasContextMenu({ children, toPointer }: { children: ReactNode; toPointer: (e: React.MouseEvent) => Point }) {
  const c = useController();
  // Where the menu opens. An iPhone sends no contextmenu event: there Radix opens it for a finger that stays down.
  const at = useRef<React.MouseEvent | null>(null);
  const selectUnder = (open: boolean) => {
    const s = c.store.getState();
    if (!open || !at.current || s.tool !== 'select') return;
    void c.hitTest(toPointer(at.current), 5 / s.view.zoom).then((id) => {
      if (id && !c.store.getState().selection.includes(id)) c.select([id]);
    });
  };
  return (
    <CM.Root modal={false} onOpenChange={selectUnder}>
      <CM.Trigger
        asChild
        onPointerDown={(e) => {
          at.current = e;
          spareField(e); // Radix opens the menu for a finger that stays down
        }}
        onContextMenu={(e) => {
          at.current = e;
          // Tools that use the right button (curve points): no menu.
          if (!spareField(e) && Controller.RIGHT_CLICK_TOOLS.has(c.store.getState().tool)) e.preventDefault();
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
