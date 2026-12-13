import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { defaultTextSpec, defaultSatin, newObject, type Design } from '@kasnak/engine-api';
import { KasnakApp } from './KasnakApp';
import { createMockEngine, type MockEngineOptions } from './testing/mockEngine';
import { SETTINGS } from './store/controller';
import { makePathObject } from './lib/objects';
import { rectanglePath } from './lib/shapes';

afterEach(cleanup);

function demoDesign(): Design {
  const d = createMockEngine().mock.getDesign();
  const rect = makePathObject(rectanglePath({ x: -20, y: -20 }, { x: 20, y: 20 }), 2, 'Big square');
  const text = newObject({ type: 'text', ...defaultTextSpec(), text: 'HELLO' }, { type: 'satin', ...defaultSatin() }, 0, 'Greeting');
  d.objects = [rect, text];
  return d;
}

async function renderApp(opts: MockEngineOptions = {}) {
  // D-69: the studio style shows the full menu bar these tests open
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true, [SETTINGS.uiStyle]: 'studio' }, ...opts });
  const utils = render(<KasnakApp engine={engine} />);
  // properties panel ready (language independent)
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  return { engine, ...utils };
}

describe('<KasnakApp/>', () => {
  it('renders the shell with menus, tools, panels and status', async () => {
    await renderApp({ design: demoDesign() });
    expect(screen.getByRole('button', { name: 'File' })).toBeTruthy();
    expect(screen.getByRole('toolbar', { name: 'Tools' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Rectangle' })).toBeTruthy();
    expect(screen.getByRole('application', { name: 'Design canvas' })).toBeTruthy();
    expect(screen.getByText('Sewing order')).toBeTruthy();
    // status bar summary arrives after the heavy refresh
    await waitFor(() => expect(screen.getAllByText('Stitches').length).toBeGreaterThan(0));
    expect(screen.getAllByText('Big square').length).toBeGreaterThan(0);
  });

  it('switches tools with keyboard shortcuts', async () => {
    await renderApp();
    const rectBtn = screen.getByRole('button', { name: 'Rectangle' });
    expect(rectBtn.getAttribute('aria-pressed')).toBe('false');
    fireEvent.keyDown(window, { key: 'r' });
    await waitFor(() => expect(rectBtn.getAttribute('aria-pressed')).toBe('true'));
    fireEvent.keyDown(window, { key: 'Escape' });
    await waitFor(() => expect(screen.getByRole('button', { name: 'Select and move' }).getAttribute('aria-pressed')).toBe('true'));
  });

  it('selects from the sequence list and edits the stitch type in the properties panel', async () => {
    const { engine } = await renderApp({ design: demoDesign() });
    const list = screen.getByRole('listbox', { name: 'Sewing order' });
    const card = within(list).getAllByRole('option')[0];
    fireEvent.pointerDown(card, { button: 0, clientX: 0 });
    fireEvent.pointerUp(card, { button: 0, clientX: 0 });
    await screen.findByRole('radiogroup', { name: 'Stitch type' });
    const satin = screen.getByRole('radio', { name: 'Satin' });
    // short label as the accessible name, the hint as its description (QA B8)
    expect(satin.getAttribute('aria-describedby')).toBeTruthy();
    expect(document.getElementById(satin.getAttribute('aria-describedby')!)?.textContent).toMatch(/Shiny zig-zag/);
    fireEvent.click(satin);
    await waitFor(() => expect(engine.mock.getDesign().objects[0].stitch.type).toBe('satin'));
    // one undo step with a readable label
    await waitFor(() => expect(screen.getByRole('button', { name: 'Undo Stitch type: Satin' })).toBeTruthy());
    fireEvent.keyDown(window, { key: 'z', ctrlKey: true });
    await waitFor(() => expect(engine.mock.getDesign().objects[0].stitch.type).toBe('fill'));
  });

  it('lets satin on a closed shape be a border along the outline or fill the shape', async () => {
    const { engine } = await renderApp({ design: demoDesign() });
    const card = within(screen.getByRole('listbox', { name: 'Sewing order' })).getAllByRole('option')[0];
    fireEvent.pointerDown(card, { button: 0 });
    fireEvent.pointerUp(card, { button: 0 });
    fireEvent.click(await screen.findByRole('radio', { name: 'Satin' }));
    const mode = await screen.findByRole('radiogroup', { name: 'Satin on this shape' });
    expect(within(mode).getByRole('radio', { name: 'Fill the shape' }).getAttribute('aria-checked')).toBe('true');
    expect(screen.queryByLabelText('Width', { selector: 'input[type=text]' })).toBeNull();
    fireEvent.click(within(mode).getByRole('radio', { name: 'Border along the outline' }));
    await waitFor(() => expect(engine.mock.getDesign().objects[0].stitch).toMatchObject({ type: 'satin', centre_line: true }));
    await screen.findByLabelText('Width', { selector: 'input[type=text]' });
  });

  it('stitch angle: satin switches Automatic ↔ Fixed; quick angles; contour explains it has none', async () => {
    const { engine } = await renderApp({ design: demoDesign() });
    const card = within(screen.getByRole('listbox', { name: 'Sewing order' })).getAllByRole('option')[0];
    fireEvent.pointerDown(card, { button: 0 });
    fireEvent.pointerUp(card, { button: 0 });
    // fill: fixed angle only (no toggle), quick buttons
    await screen.findByRole('group', { name: 'Quick angles' });
    expect(screen.queryByRole('radiogroup', { name: 'Stitch angle' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: '90°' }));
    await waitFor(() => expect(engine.mock.getDesign().objects[0].stitch).toMatchObject({ type: 'fill', angle_deg: 90 }));
    // satin: automatic by default
    fireEvent.click(screen.getByRole('radio', { name: 'Satin' }));
    const mode = await screen.findByRole('radiogroup', { name: 'Stitch angle' });
    await waitFor(() => expect(within(mode).getByRole('radio', { name: 'Automatic' }).getAttribute('aria-checked')).toBe('true'));
    expect(screen.queryByRole('group', { name: 'Quick angles' })).toBeNull();
    fireEvent.click(within(mode).getByRole('radio', { name: 'Fixed' }));
    await waitFor(() => expect(engine.mock.getDesign().objects[0].stitch).toMatchObject({ type: 'satin', angle_deg: 0 }));
    fireEvent.click(await screen.findByRole('button', { name: '135°' }));
    await waitFor(() => expect(engine.mock.getDesign().objects[0].stitch).toMatchObject({ angle_deg: 135 }));
    fireEvent.click(within(screen.getByRole('radiogroup', { name: 'Stitch angle' })).getByRole('radio', { name: 'Automatic' }));
    await waitFor(() => expect(engine.mock.getDesign().objects[0].stitch).toMatchObject({ angle_deg: null }));
    // contour: no angle, but a hint saying so
    fireEvent.click(screen.getByRole('radio', { name: 'Contour' }));
    await screen.findByText(/Contour rows follow the outline/);
  });

  it('stitch angle: one value applies to every selected fill, satin and text as one batch', async () => {
    const d = demoDesign();
    d.objects.push({ ...makePathObject(rectanglePath({ x: 30, y: 0 }, { x: 40, y: 10 }), 0, 'Satin square'), stitch: { ...defaultSatin(), type: 'satin' } });
    const { engine } = await renderApp({ design: d });
    fireEvent.keyDown(window, { key: 'a', ctrlKey: true });
    await screen.findByText('3 objects selected');
    const quick = await screen.findByRole('group', { name: 'Quick angles' });
    fireEvent.click(within(quick).getByRole('button', { name: '45°' }));
    await waitFor(() => {
      const objs = engine.mock.getDesign().objects;
      expect(objs[0].stitch).toMatchObject({ type: 'fill', angle_deg: 45 });
      expect(objs[1].shape).toMatchObject({ type: 'text', angle_deg: 45 });
      expect(objs[2].stitch).toMatchObject({ type: 'satin', angle_deg: 45 });
    });
    // one undo step reverts all three
    fireEvent.keyDown(window, { key: 'z', ctrlKey: true });
    await waitFor(() => expect(engine.mock.getDesign().objects[2].stitch).toMatchObject({ angle_deg: null }));
    expect(engine.mock.getDesign().objects[1].shape).toMatchObject({ angle_deg: null });
  });

  it('shows text properties for text objects', async () => {
    await renderApp({ design: demoDesign() });
    const list = screen.getByRole('listbox', { name: 'Sewing order' });
    const card = within(list).getAllByRole('option')[1];
    fireEvent.pointerDown(card, { button: 0 });
    fireEvent.pointerUp(card, { button: 0 });
    const area = (await screen.findByLabelText('Text', { selector: 'textarea' })) as HTMLTextAreaElement;
    expect(area.value).toBe('HELLO');
    expect(screen.getByRole('radiogroup', { name: 'Baseline' })).toBeTruthy();
    // text has the same Automatic / Fixed stitch angle control
    expect(within(screen.getByRole('radiogroup', { name: 'Stitch angle' })).getByRole('radio', { name: 'Automatic' }).getAttribute('aria-checked')).toBe('true');
  });

  it('switches the whole UI to Turkish', async () => {
    const { engine } = await renderApp({ settings: { [SETTINGS.firstRun]: true, [SETTINGS.uiStyle]: 'studio', [SETTINGS.language]: 'tr' } });
    await screen.findByRole('button', { name: 'Dosya' });
    expect(screen.getByText('Dikiş sırası')).toBeTruthy();
    expect(engine.mock.settings.get(SETTINGS.language)).toBe('tr');
  });

  it('shows the first-launch wizard with templates', async () => {
    const engine = createMockEngine({ settings: {} });
    render(<KasnakApp engine={engine} />);
    await screen.findByText('Welcome to Kasnak');
    fireEvent.click(screen.getByRole('radio', { name: /I don’t know/ }));
    fireEvent.click(screen.getByRole('button', { name: /Next/ }));
    fireEvent.click(await screen.findByRole('button', { name: /Heart with border/ }));
    await waitFor(() => expect(engine.mock.getDesign().objects).toHaveLength(2));
    expect(engine.mock.settings.get(SETTINGS.firstRun)).toBe(true);
    // "I don't know" → the most common home format, PES (UX F13)
    expect(engine.mock.settings.get(SETTINGS.machine)).toBe('generic-pes');
  });

  it('web edition: shows the desktop link and hides desktop-only features', async () => {
    const { engine } = await renderApp({ platform: 'web' });
    const link = screen.getByRole('button', { name: /Get the desktop app/ });
    fireEvent.click(link);
    expect(engine.mock.urls).toEqual(['https://kasnak.org']);
    expect(screen.queryByRole('button', { name: 'AI assistant' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Image to embroidery…' })).toBeNull();
  });

  it('opens the export dialog with the machine format first', async () => {
    const { engine } = await renderApp({ design: demoDesign() });
    await act(async () => {
      fireEvent.keyDown(window, { key: 'e', ctrlKey: true });
    });
    const dialog = await screen.findByRole('dialog');
    const formats = within(within(dialog).getByRole('group', { name: 'Format' })).getAllByRole('checkbox');
    expect(formats.map((f) => f.closest('label')!.textContent)).toEqual(['All formats', expect.stringContaining('.vp3'), ...Array(5).fill(expect.any(String))]);
    expect((formats[1] as HTMLInputElement).checked).toBe(true);
    fireEvent.click(within(dialog).getByRole('button', { name: /Export as VP3/ }));
    await waitFor(() => expect(engine.mock.saved.at(-1)?.name).toMatch(/\.vp3$/));
  });

  it('B3: the top bar folds into compact levels instead of overlapping', async () => {
    // jsdom has no layout: make the top bar report overflow until it is compact enough.
    const sw = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'scrollWidth');
    const cw = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'clientWidth');
    Object.defineProperty(HTMLElement.prototype, 'scrollWidth', {
      configurable: true,
      get(this: HTMLElement) {
        return this.classList.contains('k-topbar') ? 1000 - Number(this.dataset.compact ?? 0) * 100 : 0;
      },
    });
    Object.defineProperty(HTMLElement.prototype, 'clientWidth', {
      configurable: true,
      get(this: HTMLElement) {
        return this.classList.contains('k-topbar') ? 620 : 0;
      },
    });
    try {
      await renderApp({ platform: 'web' });
      const bar = document.querySelector('.k-topbar') as HTMLElement;
      await waitFor(() => expect(bar.dataset.compact).toBe('4'));
      expect(screen.queryByRole('navigation', { name: 'Main menu' })).toBeNull();
      expect(screen.getByRole('button', { name: 'Main menu' })).toBeTruthy(); // ☰
      expect(screen.getByRole('button', { name: 'Get the desktop app (free)' })).toBeTruthy(); // icon form
      expect(within(bar).getByRole('button', { name: 'Fabric' })).toBeTruthy(); // icon-only picker keeps a name (ui-fixes: the Design panel's Fabric group is a button too)
    } finally {
      if (sw) Object.defineProperty(HTMLElement.prototype, 'scrollWidth', sw);
      if (cw) Object.defineProperty(HTMLElement.prototype, 'clientWidth', cw);
    }
  });

  it('B12: "Start from a template" in the empty state goes straight to the templates', async () => {
    const { engine } = await renderApp();
    fireEvent.click(screen.getByRole('button', { name: /Start from a template/ }));
    await screen.findByRole('button', { name: /Heart with border/ });
    expect(screen.queryByText('Which machine do you sew on?')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: /Heart with border/ }));
    await waitFor(() => expect(engine.mock.getDesign().objects).toHaveLength(2));
    expect(engine.mock.settings.has(SETTINGS.machine)).toBe(false);
  });

  it('MCP: settings toggle shows endpoint, masked token and copyable snippets; status bar indicator', async () => {
    const writes: string[] = [];
    Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async (s: string) => void writes.push(s) } });
    await renderApp();
    fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
    const section = await screen.findByRole('region', { name: 'AI apps (MCP)' });
    expect(within(section).getByText(/read and edit the open design/)).toBeTruthy();
    expect(within(section).queryByText('Address')).toBeNull();
    fireEvent.click(within(section).getByRole('switch', { name: 'Allow AI apps' }));
    await within(section).findByText('http://127.0.0.1:47123/mcp');
    expect(within(section).queryByText('mock-token-0001')).toBeNull(); // masked
    fireEvent.click(within(section).getByRole('button', { name: 'Show the token' }));
    expect(within(section).getByText('mock-token-0001')).toBeTruthy();
    fireEvent.click(within(section).getByRole('button', { name: 'Copy the Claude Code setup' }));
    await waitFor(() => expect(writes.at(-1)).toMatch(/claude mcp add/));
    expect(within(section).getByText('No AI app has used Kasnak yet.')).toBeTruthy();
    // status bar: indicator while enabled; it opens the section
    fireEvent.keyDown(document.activeElement ?? window, { key: 'Escape' });
    const indicator = await screen.findByRole('button', { name: 'AI apps on' });
    fireEvent.click(indicator);
    await screen.findByRole('region', { name: 'AI apps (MCP)' });
  });

  it('MCP web: explains that the browser lacks WebMCP', async () => {
    await renderApp({ platform: 'web', mcpAvailable: false });
    fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
    await screen.findByText(/doesn’t support WebMCP yet/);
    expect(screen.getByRole('switch', { name: 'Allow AI apps' }).hasAttribute('disabled')).toBe(true);
  });

  it('opens the AI panel and the provider dialog', async () => {
    await renderApp();
    fireEvent.click(screen.getByRole('button', { name: 'AI assistant' }));
    await screen.findByText(/Connect an AI/);
    fireEvent.click(screen.getByRole('button', { name: 'Add a provider…' }));
    await screen.findByText('AI providers', { selector: 'h2' });
  });
});
