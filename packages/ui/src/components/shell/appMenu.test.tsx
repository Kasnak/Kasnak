import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, render, screen, waitFor } from '@testing-library/react';
import type { AppMenuItem, AppMenuSection, HostApi } from '@kasnak/engine-api';
import { createI18n } from '../../i18n';
import { createMockEngine } from '../../testing/mockEngine';
import { Controller, SETTINGS } from '../../store/controller';
import { createAppStore } from '../../store/store';
import { createActions, type Action } from '../../app/actions';
import { KasnakApp } from '../../KasnakApp';
import { buildAppMenu, runAppMenuAction } from './appMenu';

async function setup() {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true } });
  const store = createAppStore();
  const i18n = createI18n('en');
  const c = new Controller(engine, store, i18n);
  await c.init();
  await c.settled();
  return { c, actions: createActions(c), t: i18n.t.bind(i18n) as (k: string) => string };
}

const ids = (items: AppMenuItem[]) => items.map((i) => (i.kind === 'action' ? i.id : i.kind === 'native' ? `native:${i.item}` : '-'));
const menu = (menus: AppMenuSection[], label: string) => menus.find((m) => m.label === label)!;

afterEach(cleanup);

describe('macOS menu bar', () => {
  it('has the top bar menus with their shortcuts, the system clipboard commands and ticks', async () => {
    const { c, actions, t } = await setup();
    const { app, menus } = buildAppMenu(actions, c.store.getState(), t);
    expect(menus.map((m) => m.label)).toEqual(expect.arrayContaining(['File', 'Edit', 'Arrange', 'Decorate', 'View', 'Help']));
    const save = menu(menus, 'File').items.find((i) => i.kind === 'action' && i.id === 'file.save');
    expect(save).toMatchObject({ kind: 'action', keys: 'mod+s', enabled: true });
    const edit = ids(menu(menus, 'Edit').items);
    expect(edit).toEqual(expect.arrayContaining(['edit.undo', 'native:cut', 'native:copy', 'native:paste', 'edit.selectAll']));
    expect(edit).not.toContain('edit.copy');
    const grid = menu(menus, 'View').items.find((i) => i.kind === 'action' && i.id === 'view.grid');
    expect(grid).toMatchObject({ checked: c.store.getState().showGrid });
    // About and Settings live in the Kasnak menu, as on every Mac.
    expect(ids(app)).toEqual(['help.about', '-', 'help.settings']);
    expect(ids(menu(menus, 'Help').items)).not.toContain('help.about');
    for (const m of [{ label: 'Kasnak', items: app }, ...menus]) {
      const shape = ids(m.items).join(' ');
      expect(shape, m.label).not.toMatch(/^- |  | - - | -$/);
    }
  });

  it('runs a chosen item only when it is enabled and no dialog is open', async () => {
    const { c } = await setup();
    const run = vi.fn();
    const off: Action = { id: 'x.off', group: 'edit', label: 'x', run, enabled: () => false };
    const on: Action = { id: 'x.on', group: 'edit', label: 'x', run };
    runAppMenuAction(c, [off, on], 'x.off');
    expect(run).not.toHaveBeenCalled();
    runAppMenuAction(c, [off, on], 'x.on');
    expect(run).toHaveBeenCalledTimes(1);
    c.openDialog({ kind: 'settings' });
    runAppMenuAction(c, [off, on], 'x.on');
    expect(run).toHaveBeenCalledTimes(1);
  });

  it('sends Undo to a focused text field instead of the design', async () => {
    const { c } = await setup();
    const run = vi.fn();
    const input = document.createElement('input');
    document.body.appendChild(input);
    input.focus();
    const exec = vi.fn(() => true);
    (document as unknown as { execCommand: typeof exec }).execCommand = exec;
    runAppMenuAction(c, [{ id: 'edit.undo', group: 'edit', label: 'x', run }], 'edit.undo');
    expect(exec).toHaveBeenCalledWith('undo');
    expect(run).not.toHaveBeenCalled();
    input.remove();
  });

  it('hides the in-window menus when the host shows the menu bar', async () => {
    const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true } });
    const set = vi.fn(async () => undefined);
    (engine.host as HostApi).appMenu = { set };
    render(<KasnakApp engine={engine} />);
    await waitFor(() => expect(set).toHaveBeenCalled());
    expect(screen.queryByRole('navigation', { name: 'Main menu' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Main menu' })).toBeNull();
    const [, menus] = set.mock.calls[0] as unknown as [AppMenuItem[], AppMenuSection[]];
    expect(menus.map((m) => m.label)).toContain('File');
  });
});
