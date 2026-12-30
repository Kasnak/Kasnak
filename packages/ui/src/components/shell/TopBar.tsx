// Top bar: app menus, document name, undo/redo, machine + hoop, fabric, AI, export, settings.
//
// Responsive by measurement, not breakpoints: the bar renders at "compact level" 0 and, while
// its content overflows, steps up a level (desktop link → icon, pickers lose their sub-line,
// then their text, menus fold into one ☰ menu, …). Text widths differ per language, so this
// never overlaps at any width ≥ 375 px in English or Turkish.

import { useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import * as Menu from '@radix-ui/react-dropdown-menu';
import * as Popover from '@radix-ui/react-popover';
import { Check, ChevronDown, ChevronRight, CircleArrowUp, Cpu, Download, ExternalLink, Frame, Laptop, Menu as MenuIcon, Play, Redo2, Settings, Shirt, Sparkles, Undo2 } from 'lucide-react';
import { useApp, useController } from '../../app/context';
import { formatCombo, type Action, type ActionGroup } from '../../app/actions';
import { openWithoutKeyboard, useUiStyle } from '../../app/device';
import { useActions, useShortcut } from '../../app/useActions';
import { installUpdate, showReleaseNotes, skipUpdate } from '../../app/updates';
// ui-shell (K1/K2): quick strip (CU-05), Show items (CV-10), pin from menus
import { QuickStrip, togglePin } from './QuickStrip';
import { ShowMenuItems } from './ShowPopover';
import { Eye, Plus, Star } from 'lucide-react';
import { addUserHoop, chooseHoop, hoopChoices } from '../../lib/userHoops';
import { chooseMachine } from '../../lib/userMachines';
import { machineName } from '../panels/MachineSection';
import { HoopForm } from '../panels/HoopSection';
import { MachineBrowser } from '../../machines/MachineBrowser';
import { currentFabric, currentHoop, currentMachine, documentName, FABRIC_COLORS, isDirty } from '../../store/store';
import { IconButton, Tip } from '../common/controls';
import { Logo } from './Logo';
import { cmdLabel, displayLabel, fabricLabel } from '../../app/labels';
// ui-fn (arrange/digitize), owner report 2026-10-27: the Decorate menu (its entries leave Arrange)
import { DECORATE_IDS, DecorateMenuItems } from './DecorateMenu';
import { FINISH_TOOLS } from '../../store/controller';

/**
 * Compact levels (each includes the previous ones):
 * 1 desktop link as icon · 2 pickers without sub-line · 3 pickers icon-only · 4 menus in one ☰ ·
 * 5 no logo text, no desktop link · 6 icon-only Export and Final look · 7 no fabric picker / settings button ·
 * 8 no machine picker (both stay reachable in the Design panel and the ☰ menu).
 */
export const MAX_COMPACT = 8;

function MenuItems({ actions, ids }: { actions: Action[]; ids: (string | '-')[] }) {
  const { t } = useTranslation();
  const c = useController();
  const state = useApp((s) => s);
  return (
    <>
      {ids.map((id, i) => {
        if (id === '-') return <Menu.Separator key={`sep${i}`} className="k-menu-sep" />;
        const a = actions.find((x) => x.id === id);
        if (!a) return null;
        const enabled = a.enabled ? a.enabled(state) : true;
        const Icon = a.icon;
        return (
          <Menu.Item
            key={a.id}
            className="k-menu-item"
            disabled={!enabled}
            onSelect={() => a.run()}
            // Right-click a menu command to pin it to the quick strip (CU-05).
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
    </>
  );
}

function CheckItem({ checked, label, shortcut, onChange }: { checked: boolean; label: string; shortcut?: string; onChange: () => void }) {
  return (
    <Menu.CheckboxItem className="k-menu-item" checked={checked} onCheckedChange={onChange} onSelect={(e) => e.preventDefault()}>
      <span className="k-menu-icon">{checked && <Check size={15} aria-hidden />}</span>
      <span className="k-menu-label">{label}</span>
      {shortcut && <span className="k-menu-shortcut">{formatCombo(shortcut)}</span>}
    </Menu.CheckboxItem>
  );
}

// ui-production / ui-library (K3): export set, vector export, Print / PDF, recent exports; library, USB, share, templates.
// Ids an edition does not offer render nothing.
export const FILE_IDS = [
  'file.new', 'file.newTab', 'file.open', 'file.import', 'file.importImage', 'file.addBackdrop', 'view.library', '-',
  'file.save', 'file.saveAs', '-',
  'file.export', 'file.exportSet', 'file.exportPng', 'file.exportVector', 'file.saveToUsb', 'file.share', 'file.saveAsTemplate', '-',
  'file.report', 'file.exportHistory', 'file.personalise' /* ui-decor (K5): web personalisation (LT-23) */, '-',
  'file.closeTab',
];
export const EDIT_IDS = ['edit.undo', 'edit.redo', '-', 'edit.cut', 'edit.copy', 'edit.paste', 'edit.pasteInPlace', 'edit.duplicate', 'edit.delete', '-', 'edit.addBorder', 'edit.addHole', '-', 'edit.selectAll', 'edit.deselect', '-', 'edit.autoSequence'];
export const HELP_IDS = ['help.context', 'help.palette', 'help.shortcuts', 'help.customiseKeys', '-', 'help.lessons', 'help.welcome', 'help.settings', '-', 'help.website', 'help.reportProblem', 'help.updates', 'help.about'];

/** Items of the View menu (also used inside the compact ☰ menu). */
function ViewItems({ actions }: { actions: Action[] }) {
  const { t } = useTranslation();
  const c = useController();
  const showGrid = useApp((s) => s.showGrid);
  const showRulers = useApp((s) => s.showRulers);
  const showJumps = useApp((s) => s.showJumps);
  const sequenceOpen = useApp((s) => s.sequenceOpen);
  const renderMode = useApp((s) => s.renderMode);
  const simOpen = useApp((s) => s.simulator.open);
  const hasObjects = useApp((s) => (s.design?.objects.length ?? 0) > 0);
  const fabricColor = useApp((s) => s.fabricColor);
  const find = (id: string) => actions.find((a) => a.id === id);
  // Shown keys follow custom shortcuts (CU-03).
  const keyOf = (id: string) => find(id)?.keys?.[0];
  const snapOn = useApp((s) => s.snapPrefs.enabled);
  const smartOn = useApp((s) => s.snapPrefs.smart);
  return (
    <>
      {c.engine.features.realisticRender && (
        <>
          <Menu.RadioGroup value={renderMode} onValueChange={(v) => c.setRenderMode(v as 'flat' | 'realistic')}>
            <Menu.RadioItem className="k-menu-item" value="flat" onSelect={(e) => e.preventDefault()}>
              <span className="k-menu-icon">{renderMode === 'flat' && <Check size={15} aria-hidden />}</span>
              <span className="k-menu-label">{t('view.flat')}</span>
            </Menu.RadioItem>
            <Menu.RadioItem className="k-menu-item" value="realistic" onSelect={(e) => e.preventDefault()}>
              <span className="k-menu-icon">{renderMode === 'realistic' && <Check size={15} aria-hidden />}</span>
              <span className="k-menu-label">{t('view.realistic')}</span>
              {keyOf('view.realistic') && <span className="k-menu-shortcut">{formatCombo(keyOf('view.realistic')!)}</span>}
            </Menu.RadioItem>
          </Menu.RadioGroup>
          <Menu.Separator className="k-menu-sep" />
        </>
      )}
      <CheckItem checked={showJumps} label={t('view.jumps')} shortcut={keyOf('view.jumps')} onChange={() => find('view.jumps')?.run()} />
      <CheckItem checked={showGrid} label={t('view.grid')} shortcut={keyOf('view.grid')} onChange={() => find('view.grid')?.run()} />
      <CheckItem checked={showRulers} label={t('view.rulers')} shortcut={keyOf('view.rulers')} onChange={() => find('view.rulers')?.run()} />
      <CheckItem checked={sequenceOpen} label={t('view.sequence')} shortcut={keyOf('view.sequence')} onChange={() => find('view.sequence')?.run()} />
      <CheckItem checked={simOpen} label={t('view.simulator')} shortcut={keyOf('view.simulator')} onChange={() => hasObjects && find('view.simulator')?.run()} />
      {/* ui-shell (K1/K2): display filters, density, garment underlay, history (CV-10/23/16, SE-09) */}
      <Menu.Sub>
        <Menu.SubTrigger className="k-menu-item">
          <span className="k-menu-icon">
            <Eye size={15} aria-hidden />
          </span>
          <span className="k-menu-label">{t('shell.show.title')}</span>
          <ChevronRight size={14} aria-hidden className="k-menu-chevron" />
        </Menu.SubTrigger>
        <Menu.Portal>
          <SubContent>
            <ShowMenuItems />
          </SubContent>
        </Menu.Portal>
      </Menu.Sub>
      <Menu.Sub>
        <Menu.SubTrigger className="k-menu-item">
          <span className="k-menu-icon">
            <span className="k-fabric-dot" style={{ background: fabricColor }} />
          </span>
          <span className="k-menu-label">{t('view.fabricColor')}</span>
          <ChevronRight size={14} aria-hidden className="k-menu-chevron" />
        </Menu.SubTrigger>
        <Menu.Portal>
          <SubContent>
            <Menu.RadioGroup value={fabricColor} onValueChange={(v) => c.setFabricColor(v)}>
              {FABRIC_COLORS.map((f) => (
                <Menu.RadioItem key={f.id} className="k-menu-item" value={f.color} onSelect={(e) => e.preventDefault()}>
                  <span className="k-menu-icon">{fabricColor === f.color ? <Check size={15} aria-hidden /> : null}</span>
                  <span className="k-fabric-dot" style={{ background: f.color }} aria-hidden />
                  <span className="k-menu-label">{t(`fabricColors.${f.id}`)}</span>
                </Menu.RadioItem>
              ))}
            </Menu.RadioGroup>
          </SubContent>
        </Menu.Portal>
      </Menu.Sub>
      <Menu.Separator className="k-menu-sep" />
      <MenuItems actions={actions} ids={['view.finalLook', 'view.productPreview']} />
      <Menu.Separator className="k-menu-sep" />
      <MenuItems actions={actions} ids={['view.zoomIn', 'view.zoomOut', 'view.fit', 'view.zoom100', 'view.zoomSelection', 'view.zoomHoop', 'view.previous']} />
      {/* ui-k45 (glyphLayout / hooping preview): hooping mode and the hoop template grid (HO-07, HO-06) */}
      <Menu.Separator className="k-menu-sep" />
      <MenuItems actions={actions} ids={['arrange.hooping', 'view.hoopTemplate']} />
      {/* ui-canvas (K1): snapping, guides, true-size calibration */}
      {find('view.snap') && (
        <>
          <Menu.Separator className="k-menu-sep" />
          <CheckItem checked={snapOn} label={t(find('view.snap')!.label)} shortcut={keyOf('view.snap')} onChange={() => find('view.snap')?.run()} />
          {find('view.smartGuides') && (
            <CheckItem checked={smartOn} label={t(find('view.smartGuides')!.label)} shortcut={keyOf('view.smartGuides')} onChange={() => find('view.smartGuides')?.run()} />
          )}
        </>
      )}
      <MenuItems actions={actions} ids={['view.centreGuides', 'view.clearGuides', 'view.trueSize']} />
    </>
  );
}

function AppMenu({ label, children }: { label: string; children: ReactNode }) {
  return (
    <Menu.Root modal={false}>
      <Menu.Trigger className="k-menubar-trigger">{label}</Menu.Trigger>
      <Menu.Portal>
        <Menu.Content className="k-menu" align="start" sideOffset={4} collisionPadding={8}>
          {children}
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  );
}

/** A phone has no room beside a menu: there the next one lies over it. */
function SubContent({ children }: { children: ReactNode }) {
  const phone = useApp((s) => s.phone);
  return (
    <Menu.SubContent className="k-menu" collisionPadding={8} sideOffset={phone === 'portrait' ? -200 : 0}>
      {children}
    </Menu.SubContent>
  );
}

function SubMenu({ label, children }: { label: string; children: ReactNode }) {
  return (
    <Menu.Sub>
      <Menu.SubTrigger className="k-menu-item">
        <span className="k-menu-icon" />
        <span className="k-menu-label">{label}</span>
        <ChevronRight size={14} aria-hidden className="k-menu-chevron" />
      </Menu.SubTrigger>
      <Menu.Portal>
        <SubContent>
          {children}
        </SubContent>
      </Menu.Portal>
    </Menu.Sub>
  );
}

export function TopBar() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const actions = useActions();
  const group = (g: ActionGroup) => actions.filter((a) => a.group === g).map((a) => a.id);
  const arrangeIds = [...group('arrange').slice(0, 6), '-', ...group('arrange').slice(6)].filter((id) => !DECORATE_IDS.has(id));
  // ui-shell (K1/K2): ui-arrange's shaping commands get their own menu (D-42)
  const shapeIds = group('shape');
  const quickCount = useApp((s) => s.quickStrip.length);
  const undoKey = useShortcut('edit.undo');
  const redoKey = useShortcut('edit.redo');
  const aiKey = useShortcut('view.ai');
  const settingsKey = useShortcut('help.settings');
  const exportKey = useShortcut('file.export');
  const finalKey = useShortcut('view.finalLook');
  const simKey = useShortcut('view.simulator');
  const doc = useApp((s) => s.doc);
  const placing = useApp((s) => s.toolPreview !== null && FINISH_TOOLS.has(s.tool));
  const name = useApp((s) => documentName(s, t('app.untitled')));
  const dirty = useApp(isDirty);
  const aiOpen = useApp((s) => s.aiOpen);
  const hasObjects = useApp((s) => (s.design?.objects.length ?? 0) > 0);
  const simOpen = useApp((s) => s.simulator.open);
  const machineId = useApp((s) => s.design?.settings.machine ?? '');
  const fabricId = useApp((s) => s.design?.settings.fabric ?? '');
  const hoopId = useApp((s) => s.design?.settings.hoop ?? '');
  const update = useApp((s) => s.update);
  const web = c.engine.platform === 'web';
  // Desktop on macOS: the menus live in the system menu bar (`useAppMenu`).
  const nativeMenu = !!c.root.host.appMenu;
  const openDesktopSite = () => void c.engine.host.openUrl('https://kasnak.org');

  // ----- adaptive compact level -----
  // D-121: a phone starts from the tightest bar (machine, fabric and settings are in the panel and the menu)
  const phone = useApp((s) => s.phone);
  const roomiest = phone ? MAX_COMPACT : 0;
  const barRef = useRef<HTMLElement>(null);
  const [level, setLevel] = useState(roomiest);
  const [width, setWidth] = useState(0);
  // D-69: canvas first and guided keep the menus behind one button (the logo, or a labelled Menu button)
  const uiStyle = useUiStyle();
  const folded = level >= 4 || uiStyle !== 'studio';
  const measureKey = `${width}|${phone}|${uiStyle}|${i18n.language}|${name}|${dirty}|${machineId}|${fabricId}|${hoopId}|${aiOpen}|${quickCount}|${update}`;
  const lastKey = useRef('');
  useLayoutEffect(() => {
    const el = barRef.current;
    if (!el) return;
    if (lastKey.current !== measureKey) {
      // Something that changes widths: start again from the roomiest layout.
      lastKey.current = measureKey;
      if (level !== roomiest) {
        setLevel(roomiest);
        return;
      }
    }
    if (el.scrollWidth > el.clientWidth + 1 && level < MAX_COMPACT) setLevel(level + 1);
  }, [measureKey, level, roomiest]);
  useLayoutEffect(() => {
    const el = barRef.current;
    if (!el || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => setWidth(Math.round(el.clientWidth)));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  return (
    <header className="k-topbar" ref={barRef} data-compact={level}>
      <div className="k-topbar-left">
        {!phone && (uiStyle !== 'canvas' || nativeMenu) && <Logo compact={level >= 5} />}
        {nativeMenu ? null : !folded ? (
          <nav className="k-menubar" aria-label={t('menu.menubar')}>
            <AppMenu label={t('menu.file')}>
              <MenuItems actions={actions} ids={FILE_IDS} />
            </AppMenu>
            <AppMenu label={t('menu.edit')}>
              <MenuItems actions={actions} ids={EDIT_IDS} />
            </AppMenu>
            <AppMenu label={t('menu.arrange')}>
              <MenuItems actions={actions} ids={arrangeIds} />
            </AppMenu>
            {shapeIds.length > 0 && (
              <AppMenu label={t('menu.shape')}>
                <MenuItems actions={actions} ids={shapeIds} />
              </AppMenu>
            )}
            <AppMenu label={t('menu.decorate')}>
              <DecorateMenuItems actions={actions} />
            </AppMenu>
            <AppMenu label={t('menu.view')}>
              <ViewItems actions={actions} />
            </AppMenu>
            <AppMenu label={t('menu.help')}>
              <MenuItems actions={actions} ids={HELP_IDS} />
            </AppMenu>
          </nav>
        ) : (
          <Menu.Root modal={false}>
            <Tip label={t('menu.menubar')}>
              {uiStyle === 'canvas' ? (
                <Menu.Trigger className="k-logo-menu" aria-label={t('menu.menubar')}>
                  <Logo compact={level >= 5} />
                  <ChevronDown size={14} aria-hidden />
                </Menu.Trigger>
              ) : uiStyle === 'guided' && level < 5 ? (
                <Menu.Trigger className="k-btn ghost k-menu-btn" aria-label={t('menu.menubar')}>
                  <MenuIcon size={18} aria-hidden />
                  {t('menu.short')}
                </Menu.Trigger>
              ) : (
                <Menu.Trigger className="k-icon-btn k-hamburger" aria-label={t('menu.menubar')}>
                  <MenuIcon size={18} />
                </Menu.Trigger>
              )}
            </Tip>
            <Menu.Portal>
              <Menu.Content className="k-menu" align="start" sideOffset={4} collisionPadding={8}>
                <SubMenu label={t('menu.file')}>
                  <MenuItems actions={actions} ids={FILE_IDS} />
                </SubMenu>
                <SubMenu label={t('menu.edit')}>
                  <MenuItems actions={actions} ids={EDIT_IDS} />
                </SubMenu>
                <SubMenu label={t('menu.arrange')}>
                  <MenuItems actions={actions} ids={arrangeIds} />
                </SubMenu>
                {shapeIds.length > 0 && (
                  <SubMenu label={t('menu.shape')}>
                    <MenuItems actions={actions} ids={shapeIds} />
                  </SubMenu>
                )}
                <SubMenu label={t('menu.decorate')}>
                  <DecorateMenuItems actions={actions} />
                </SubMenu>
                <SubMenu label={t('menu.view')}>
                  <ViewItems actions={actions} />
                </SubMenu>
                <SubMenu label={t('menu.help')}>
                  <MenuItems actions={actions} ids={HELP_IDS} />
                </SubMenu>
                {web && level >= 5 && (
                  <>
                    <Menu.Separator className="k-menu-sep" />
                    <Menu.Item className="k-menu-item" onSelect={openDesktopSite}>
                      <span className="k-menu-icon">
                        <Laptop size={15} aria-hidden />
                      </span>
                      <span className="k-menu-label">{t('web.getDesktop')}</span>
                    </Menu.Item>
                  </>
                )}
              </Menu.Content>
            </Menu.Portal>
          </Menu.Root>
        )}
        {/* With tabs the tab shows (and renames) the document (UX F36). */}
        {!c.tabsSupported && <DocName name={name} dirty={dirty} />}
        <div className="k-topbar-group">
          <IconButton
            label={doc.undoLabel ? t('menu.undoX', { label: displayLabel(t, doc.undoLabel) }) : t('menu.undo')}
            shortcut={undoKey}
            disabled={!doc.canUndo && !placing}
            onClick={() => c.undoStep()}
          >
            <Undo2 size={17} />
          </IconButton>
          <IconButton
            label={doc.redoLabel ? t('menu.redoX', { label: displayLabel(t, doc.redoLabel) }) : t('menu.redo')}
            shortcut={redoKey}
            disabled={!doc.canRedo}
            onClick={() => void c.redo()}
          >
            <Redo2 size={17} />
          </IconButton>
        </div>
        {/* Quick strip (CU-05): hidden once the bar has to compact its pickers. */}
        {level < 3 && <QuickStrip />}
      </div>
      <div className="k-topbar-right">
        {update && <UpdateButton version={update} text={level < 6} />}
        {web && level < 1 && (
          <button type="button" className="k-desktop-link" onClick={openDesktopSite}>
            {t('web.getDesktop')}
            <ExternalLink size={13} aria-hidden />
          </button>
        )}
        {web && level >= 1 && level < 5 && (
          <IconButton label={t('web.getDesktop')} className="k-desktop-icon" onClick={openDesktopSite}>
            <Laptop size={17} />
          </IconButton>
        )}
        {level < 8 && <MachinePicker sub={level < 2} text={level < 3} />}
        {level < 7 && <FabricPicker text={level < 3} />}
        {c.engine.ai && (
          <IconButton label={t('ai.title')} shortcut={aiKey} active={aiOpen} onClick={() => c.store.setState({ aiOpen: !aiOpen })}>
            <Sparkles size={17} />
          </IconButton>
        )}
        {level < 7 && (
          <IconButton label={t('menu.settings')} shortcut={settingsKey} onClick={() => c.openDialog({ kind: 'settings' })}>
            <Settings size={17} />
          </IconButton>
        )}
        {/* Sew-out simulator: labelled like Final look, so the play button is easy to find */}
        <Tip label={t('sim.tip')} shortcut={simKey}>
          <button
            type="button"
            className={`k-btn${simOpen ? ' active' : ''}${level >= 6 ? ' icon' : ''}`}
            disabled={!hasObjects}
            aria-label={t('sim.button')}
            aria-pressed={simOpen}
            onClick={() => {
              // Opening from here starts playback at once: the button says "watch".
              c.openSimulator(!simOpen);
              if (!simOpen) c.simTogglePlay();
            }}
          >
            <Play size={16} aria-hidden />
            {level < 6 && t('sim.button')}
          </button>
        </Tip>
        {/* Final look: labelled in every style and at every width (only its text folds away, like Export's) */}
        <Tip label={t('finalLook.tip')} shortcut={finalKey}>
          <button
            type="button"
            className={`k-btn${level >= 6 ? ' icon' : ''}`}
            disabled={!hasObjects}
            aria-label={t('finalLook.button')}
            onClick={() => c.openDialog({ kind: 'finalLook' })}
          >
            <Shirt size={16} aria-hidden />
            {level < 6 && t('finalLook.button')}
          </button>
        </Tip>
        <Tip label={t('menu.export')} shortcut={exportKey}>
          <button
            type="button"
            className={`k-btn primary${level >= 6 ? ' icon' : ''}`}
            disabled={!hasObjects}
            aria-label={t('export.button')}
            onClick={() => c.openDialog({ kind: 'export' })}
          >
            <Download size={16} aria-hidden />
            {level < 6 && t('export.button')}
          </button>
        </Tip>
      </div>
    </header>
  );
}

/** D-104: shown only while a newer Kasnak is out. */
function UpdateButton({ version, text }: { version: string; text: boolean }) {
  const { t } = useTranslation();
  const c = useController();
  const label = t('updates.button', { version });
  return (
    <div className="k-update">
      <Tip label={label}>
        <button type="button" className={`k-btn primary${text ? '' : ' icon'}`} aria-label={label} onClick={() => void installUpdate(c)}>
          <CircleArrowUp size={16} aria-hidden />
          {text && label}
        </button>
      </Tip>
      <Menu.Root modal={false}>
        <Menu.Trigger className="k-btn primary" aria-label={t('updates.more')}>
          <ChevronDown size={14} aria-hidden />
        </Menu.Trigger>
        <Menu.Portal>
          <Menu.Content className="k-menu" align="end" sideOffset={4} collisionPadding={8}>
            <Menu.Item className="k-menu-item" onSelect={() => showReleaseNotes(c, version)}>
              <span className="k-menu-label">{t('updates.whatsNew', { version })}</span>
            </Menu.Item>
            <Menu.Item className="k-menu-item" onSelect={() => skipUpdate(c, version)}>
              <span className="k-menu-label">{t('updates.skip')}</span>
            </Menu.Item>
          </Menu.Content>
        </Menu.Portal>
      </Menu.Root>
    </div>
  );
}

function DocName({ name, dirty }: { name: string; dirty: boolean }) {
  const { t } = useTranslation();
  const c = useController();
  const [editing, setEditing] = useState(false);
  const [value, setValue] = useState(name);
  if (editing) {
    return (
      <input
        className="k-docname-input"
        autoFocus
        aria-label={t('design.name')}
        value={value}
        onChange={(e) => setValue(e.target.value)}
        onBlur={() => {
          setEditing(false);
          if (value.trim() && value.trim() !== name) void c.rename(value.trim());
        }}
        onKeyDown={(e) => {
          if (e.key === 'Enter') (e.target as HTMLInputElement).blur();
          if (e.key === 'Escape') {
            setValue(name);
            setEditing(false);
          }
        }}
      />
    );
  }
  return (
    <button
      type="button"
      className="k-docname"
      title={`${name} — ${t('design.rename')}`}
      onClick={() => {
        setValue(name);
        setEditing(true);
      }}
    >
      <span className="k-docname-text">{name}</span>
      {dirty && <span className="k-dirty-dot" aria-label={t('app.unsaved')} title={t('app.unsaved')} />}
    </button>
  );
}

function MachinePicker({ sub, text }: { sub: boolean; text: boolean }) {
  const { t } = useTranslation();
  const c = useController();
  const machines = useApp((s) => s.machines);
  const userMachines = useApp((s) => s.userMachines);
  const machine = useApp(currentMachine);
  const hoop = useApp(currentHoop);
  const hoopId = useApp((s) => s.design?.settings.hoop ?? null);
  // ui-panels (D-44): machine hoops + my hoops (+ the design's own), favourites filter
  const hoopPrefs = useApp((s) => s.hoopPrefs);
  const settings = useApp((s) => s.design?.settings);
  const [addingHoop, setAddingHoop] = useState(false);
  if (!machine) return null;
  const label = machineName(t, machine);
  const choices = hoopChoices(machine, settings, hoopPrefs);
  return (
    <Popover.Root>
      <Tip label={`${t('machine.pickerTip')}: ${label}${hoop ? ` · ${hoop.width} × ${hoop.height} ${t('units.mm')}` : ''}`}>
        <Popover.Trigger className={`k-picker${text ? '' : ' icon-only'}`} aria-label={t('machine.pickerTip')}>
          <Cpu size={15} aria-hidden />
          {text && (
            <span className="k-picker-text">
              <span className="k-picker-main">{label}</span>
              {hoop && sub && (
                <span className="k-picker-sub">
                  <Frame size={11} aria-hidden /> {hoop.width} × {hoop.height} {t('units.mm')}
                </span>
              )}
            </span>
          )}
          {text && <ChevronDown size={14} aria-hidden />}
        </Popover.Trigger>
      </Tip>
      <Popover.Portal>
        <Popover.Content className="k-popover k-machine-popover" align="end" sideOffset={6} collisionPadding={8} onOpenAutoFocus={openWithoutKeyboard}>
          <h4 className="k-popover-title">{t('machine.title')}</h4>
          {/* MA-01: brand → model by class; ui-panels (OU-03): my machines are copied into the design by chooseMachine */}
          <MachineBrowser value={machine.id} mine={userMachines} onPick={(m) => void (machines.some((b) => b.id === m.id) ? c.setMachine(m.id) : chooseMachine(c, m))} />
          <h4 className="k-popover-title">{t('machine.hoop')}</h4>
          <div className="k-chip-list">
            {choices.map((choice) => {
              const h = choice.hoop;
              const selected = h.id === (hoopId ?? machine.hoops[0]?.id);
              return (
                <button
                  key={`${choice.source}-${h.id}`}
                  type="button"
                  aria-pressed={selected}
                  className={`k-chip${selected ? ' selected' : ''}${choice.source !== 'machine' ? ' mine' : ''}`}
                  title={h.shape === 'oval' ? `${h.name} · ${h.width} × ${h.height} ${t('units.mm')} ◯` : undefined}
                  onClick={() => void chooseHoop(c, choice)}
                >
                  {choice.favourite && <Star size={11} className="k-chip-star" aria-hidden />}
                  {h.name}
                </button>
              );
            })}
            {/* MA-01: a hoop of my own, the Design panel's form */}
            <button type="button" className="k-chip" aria-expanded={addingHoop} onClick={() => setAddingHoop(!addingHoop)}>
              <Plus size={11} aria-hidden /> {t('machineList.customHoop')}
            </button>
          </div>
          {addingHoop && (
            <HoopForm
              onCancel={() => setAddingHoop(false)}
              onSave={(h) => {
                addUserHoop(c, h);
                setAddingHoop(false);
                void chooseHoop(c, { hoop: h, source: 'mine', favourite: false });
              }}
            />
          )}
          {machine.notes && <p className="k-note">{machine.notes}</p>}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

function FabricPicker({ text }: { text: boolean }) {
  const { t } = useTranslation();
  const c = useController();
  const fabrics = useApp((s) => s.fabrics);
  const fabric = useApp(currentFabric);
  if (!fabric) return null;
  const name = fabricLabel(t, fabric).name;
  return (
    <Menu.Root modal={false}>
      <Tip label={`${t('fabric.pickerTip')}: ${name}`}>
        <Menu.Trigger className={`k-picker${text ? '' : ' icon-only'}`} aria-label={t('fabric.title')}>
          <FabricIcon />
          {text && (
            <span className="k-picker-text">
              <span className="k-picker-main">{name}</span>
            </span>
          )}
          {text && <ChevronDown size={14} aria-hidden />}
        </Menu.Trigger>
      </Tip>
      <Menu.Portal>
        <Menu.Content className="k-menu k-fabric-menu" align="end" sideOffset={6} collisionPadding={8}>
          <Menu.Label className="k-menu-heading">{t('fabric.title')}</Menu.Label>
          {fabrics.map((f) => {
            const l = fabricLabel(t, f);
            return (
              <Menu.Item key={f.id} className="k-menu-item tall" onSelect={() => void c.setSettings({ fabric: f.id }, cmdLabel('cmd.fabric'))}>
                <span className="k-menu-icon">{f.id === fabric.id && <Check size={15} aria-hidden />}</span>
                <span className="k-menu-label">
                  {l.name}
                  {l.notes && <span className="k-menu-sub">{l.notes}</span>}
                </span>
              </Menu.Item>
            );
          })}
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  );
}

/** Fabric: a woven swatch with a pinked edge (our own drawing, lucide line style). The T-shirt means garments (Final look). */
function FabricIcon() {
  return (
    <svg width={15} height={15} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2} strokeLinecap="round" strokeLinejoin="round" aria-hidden>
      <path d="M4 3h16v14l-2 2.5-2-2.5-2 2.5-2-2.5-2 2.5-2-2.5-2 2.5-2-2.5z" />
      <path d="M9.5 3v14M14.5 3v14M4 8h16M4 12.5h16" strokeWidth={1.2} opacity={0.6} />
    </svg>
  );
}
