// Top bar: app menus, document name, undo/redo, machine + hoop, fabric, AI, export, settings.

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import * as Menu from '@radix-ui/react-dropdown-menu';
import * as Popover from '@radix-ui/react-popover';
import { Check, ChevronDown, Cpu, Download, ExternalLink, Frame, Redo2, Settings, Shirt, Sparkles, Undo2 } from 'lucide-react';
import { useApp, useController } from '../../app/context';
import { formatCombo, type Action, type ActionGroup } from '../../app/actions';
import { useActions } from '../../app/useActions';
import { currentFabric, currentHoop, currentMachine, documentName, isDirty } from '../../store/store';
import { IconButton, Tip } from '../common/controls';
import { Logo } from './Logo';
import { fabricLabel } from '../../app/labels';

function MenuItems({ actions, ids }: { actions: Action[]; ids: (string | '-')[] }) {
  const { t } = useTranslation();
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
          <Menu.Item key={a.id} className="k-menu-item" disabled={!enabled} onSelect={() => a.run()}>
            <span className="k-menu-icon">{Icon && <Icon size={15} aria-hidden />}</span>
            <span className="k-menu-label">{a.dynamicLabel ? a.dynamicLabel(state) : t(a.label)}</span>
            {a.keys?.[0] && <span className="k-menu-shortcut">{formatCombo(a.keys[0])}</span>}
          </Menu.Item>
        );
      })}
    </>
  );
}

function AppMenu({ label, children }: { label: string; children: React.ReactNode }) {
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

function CheckItem({ checked, label, shortcut, onChange }: { checked: boolean; label: string; shortcut?: string; onChange: () => void }) {
  return (
    <Menu.CheckboxItem className="k-menu-item" checked={checked} onCheckedChange={onChange} onSelect={(e) => e.preventDefault()}>
      <span className="k-menu-icon">{checked && <Check size={15} aria-hidden />}</span>
      <span className="k-menu-label">{label}</span>
      {shortcut && <span className="k-menu-shortcut">{formatCombo(shortcut)}</span>}
    </Menu.CheckboxItem>
  );
}

export function TopBar() {
  const { t } = useTranslation();
  const c = useController();
  const actions = useActions();
  const group = (g: ActionGroup) => actions.filter((a) => a.group === g).map((a) => a.id);
  const doc = useApp((s) => s.doc);
  const name = useApp((s) => documentName(s, t('app.untitled')));
  const dirty = useApp(isDirty);
  const showGrid = useApp((s) => s.showGrid);
  const showRulers = useApp((s) => s.showRulers);
  const showJumps = useApp((s) => s.showJumps);
  const sequenceOpen = useApp((s) => s.sequenceOpen);
  const renderMode = useApp((s) => s.renderMode);
  const aiOpen = useApp((s) => s.aiOpen);
  const simOpen = useApp((s) => s.simulator.open);
  const hasObjects = useApp((s) => (s.design?.objects.length ?? 0) > 0);
  const features = c.engine.features;
  const web = c.engine.platform === 'web';
  const find = (id: string) => actions.find((a) => a.id === id);

  return (
    <header className="k-topbar">
      <div className="k-topbar-left">
        <Logo />
        <nav className="k-menubar" aria-label={t('menu.menubar')}>
          <AppMenu label={t('menu.file')}>
            <MenuItems actions={actions} ids={['file.new', 'file.open', 'file.import', 'file.importImage', '-', 'file.save', 'file.saveAs', '-', 'file.export', 'file.exportPng']} />
          </AppMenu>
          <AppMenu label={t('menu.edit')}>
            <MenuItems
              actions={actions}
              ids={['edit.undo', 'edit.redo', '-', 'edit.cut', 'edit.copy', 'edit.paste', 'edit.duplicate', 'edit.delete', '-', 'edit.selectAll', 'edit.deselect', '-', 'edit.autoSequence']}
            />
          </AppMenu>
          <AppMenu label={t('menu.arrange')}>
            <MenuItems actions={actions} ids={[...group('arrange').slice(0, 6), '-', ...group('arrange').slice(6)]} />
          </AppMenu>
          <AppMenu label={t('menu.view')}>
            {features.realisticRender && (
              <>
                <Menu.RadioGroup value={renderMode} onValueChange={(v) => c.setRenderMode(v as 'flat' | 'realistic')}>
                  <Menu.RadioItem className="k-menu-item" value="flat" onSelect={(e) => e.preventDefault()}>
                    <span className="k-menu-icon">{renderMode === 'flat' && <Check size={15} aria-hidden />}</span>
                    <span className="k-menu-label">{t('view.flat')}</span>
                  </Menu.RadioItem>
                  <Menu.RadioItem className="k-menu-item" value="realistic" onSelect={(e) => e.preventDefault()}>
                    <span className="k-menu-icon">{renderMode === 'realistic' && <Check size={15} aria-hidden />}</span>
                    <span className="k-menu-label">{t('view.realistic')}</span>
                    <span className="k-menu-shortcut">{formatCombo('mod+shift+t')}</span>
                  </Menu.RadioItem>
                </Menu.RadioGroup>
                <Menu.Separator className="k-menu-sep" />
              </>
            )}
            <CheckItem checked={showJumps} label={t('view.jumps')} shortcut="mod+shift+j" onChange={() => find('view.jumps')?.run()} />
            <CheckItem checked={showGrid} label={t('view.grid')} shortcut="mod+'" onChange={() => find('view.grid')?.run()} />
            <CheckItem checked={showRulers} label={t('view.rulers')} shortcut="mod+shift+u" onChange={() => find('view.rulers')?.run()} />
            <CheckItem checked={sequenceOpen} label={t('view.sequence')} onChange={() => find('view.sequence')?.run()} />
            <CheckItem checked={simOpen} label={t('view.simulator')} shortcut="mod+shift+r" onChange={() => hasObjects && find('view.simulator')?.run()} />
            <Menu.Separator className="k-menu-sep" />
            <MenuItems actions={actions} ids={['view.zoomIn', 'view.zoomOut', 'view.fit', 'view.zoom100', 'view.zoomSelection']} />
          </AppMenu>
          <AppMenu label={t('menu.help')}>
            <MenuItems actions={actions} ids={['help.palette', 'help.shortcuts', '-', 'help.welcome', 'help.settings', '-', 'help.website']} />
          </AppMenu>
        </nav>
        <DocName name={name} dirty={dirty} />
        <div className="k-topbar-group">
          <IconButton
            label={doc.undoLabel ? t('menu.undoX', { label: doc.undoLabel }) : t('menu.undo')}
            shortcut={formatCombo('mod+z')}
            disabled={!doc.canUndo}
            onClick={() => void c.undo()}
          >
            <Undo2 size={17} />
          </IconButton>
          <IconButton
            label={doc.redoLabel ? t('menu.redoX', { label: doc.redoLabel }) : t('menu.redo')}
            shortcut={formatCombo('mod+y')}
            disabled={!doc.canRedo}
            onClick={() => void c.redo()}
          >
            <Redo2 size={17} />
          </IconButton>
        </div>
      </div>
      <div className="k-topbar-right">
        {web && (
          <button type="button" className="k-desktop-link" onClick={() => void c.engine.host.openUrl('https://kasnak.org')}>
            {t('web.getDesktop')}
            <ExternalLink size={13} aria-hidden />
          </button>
        )}
        <MachinePicker />
        <FabricPicker />
        {c.engine.ai && (
          <IconButton label={t('ai.title')} shortcut={formatCombo('mod+shift+a')} active={aiOpen} onClick={() => c.store.setState({ aiOpen: !aiOpen })}>
            <Sparkles size={17} />
          </IconButton>
        )}
        <IconButton label={t('menu.settings')} shortcut={formatCombo('mod+,')} onClick={() => c.openDialog({ kind: 'settings' })}>
          <Settings size={17} />
        </IconButton>
        <Tip label={t('menu.export')} shortcut={formatCombo('mod+e')}>
          <button type="button" className="k-btn primary" disabled={!hasObjects} onClick={() => c.openDialog({ kind: 'export' })}>
            <Download size={16} aria-hidden />
            {t('export.button')}
          </button>
        </Tip>
      </div>
    </header>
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
      title={t('design.rename')}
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

function MachinePicker() {
  const { t } = useTranslation();
  const c = useController();
  const machines = useApp((s) => s.machines);
  const machine = useApp(currentMachine);
  const hoop = useApp(currentHoop);
  const hoopId = useApp((s) => s.design?.settings.hoop ?? null);
  if (!machine) return null;
  return (
    <Popover.Root>
      <Tip label={t('machine.pickerTip')}>
        <Popover.Trigger className="k-picker">
          <Cpu size={15} aria-hidden />
          <span className="k-picker-text">
            <span className="k-picker-main">{machine.brand === 'Generic' ? machine.model : `${machine.brand} ${machine.model}`}</span>
            {hoop && (
              <span className="k-picker-sub">
                <Frame size={11} aria-hidden /> {hoop.width} × {hoop.height} {t('units.mm')}
              </span>
            )}
          </span>
          <ChevronDown size={14} aria-hidden />
        </Popover.Trigger>
      </Tip>
      <Popover.Portal>
        <Popover.Content className="k-popover k-machine-popover" align="end" sideOffset={6} collisionPadding={8}>
          <h4 className="k-popover-title">{t('machine.title')}</h4>
          <div className="k-option-list" role="listbox" aria-label={t('machine.title')}>
            {machines.map((m) => (
              <button
                key={m.id}
                type="button"
                role="option"
                aria-selected={m.id === machine.id}
                className={`k-option${m.id === machine.id ? ' selected' : ''}`}
                onClick={() => void c.setSettings({ machine: m.id, hoop: null }, t('cmd.machine'))}
              >
                <span className="k-option-main">{m.brand === 'Generic' ? m.model : `${m.brand} ${m.model}`}</span>
                <span className="k-option-sub">
                  {m.formats.map((f) => f.toUpperCase()).join(', ')} · {t('machine.needles', { count: m.needles })}
                </span>
              </button>
            ))}
          </div>
          <h4 className="k-popover-title">{t('machine.hoop')}</h4>
          <div className="k-chip-list">
            {machine.hoops.map((h, i) => {
              const selected = hoopId ? h.id === hoopId : i === 0;
              return (
                <button
                  key={h.id}
                  type="button"
                  aria-pressed={selected}
                  className={`k-chip${selected ? ' selected' : ''}`}
                  onClick={() => void c.setSettings({ hoop: h.id }, t('cmd.hoop'))}
                >
                  {h.name}
                </button>
              );
            })}
          </div>
          {machine.notes && <p className="k-note">{machine.notes}</p>}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

function FabricPicker() {
  const { t } = useTranslation();
  const c = useController();
  const fabrics = useApp((s) => s.fabrics);
  const fabric = useApp(currentFabric);
  if (!fabric) return null;
  return (
    <Menu.Root modal={false}>
      <Tip label={t('fabric.pickerTip')}>
        <Menu.Trigger className="k-picker">
          <Shirt size={15} aria-hidden />
          <span className="k-picker-text">
            <span className="k-picker-main">{fabricLabel(t, fabric).name}</span>
          </span>
          <ChevronDown size={14} aria-hidden />
        </Menu.Trigger>
      </Tip>
      <Menu.Portal>
        <Menu.Content className="k-menu k-fabric-menu" align="end" sideOffset={6} collisionPadding={8}>
          <Menu.Label className="k-menu-heading">{t('fabric.title')}</Menu.Label>
          {fabrics.map((f) => {
            const l = fabricLabel(t, f);
            return (
              <Menu.Item key={f.id} className="k-menu-item tall" onSelect={() => void c.setSettings({ fabric: f.id }, t('cmd.fabric'))}>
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
