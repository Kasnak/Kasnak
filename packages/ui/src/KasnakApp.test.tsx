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
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true }, ...opts });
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
    const satin = screen.getByRole('radio', { name: /Shiny zig-zag/ });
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
    fireEvent.click(await screen.findByRole('radio', { name: /Shiny zig-zag/ }));
    const mode = await screen.findByRole('radiogroup', { name: 'Satin on this shape' });
    expect(within(mode).getByRole('radio', { name: /fill the whole shape/ }).getAttribute('aria-checked')).toBe('true');
    expect(screen.queryByLabelText('Width', { selector: 'input[type=text]' })).toBeNull();
    fireEvent.click(within(mode).getByRole('radio', { name: /along the outline/ }));
    await waitFor(() => expect(engine.mock.getDesign().objects[0].stitch).toMatchObject({ type: 'satin', centre_line: true }));
    await screen.findByLabelText('Width', { selector: 'input[type=text]' });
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
  });

  it('switches the whole UI to Turkish', async () => {
    const { engine } = await renderApp({ settings: { [SETTINGS.firstRun]: true, [SETTINGS.language]: 'tr' } });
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
    expect(engine.mock.settings.get(SETTINGS.machine)).toBe('generic-vp3');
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
    const formats = within(dialog).getAllByRole('radio');
    expect(formats[0].textContent).toContain('.vp3');
    fireEvent.click(within(dialog).getByRole('button', { name: /Export VP3/ }));
    await waitFor(() => expect(engine.mock.saved.at(-1)?.name).toMatch(/\.vp3$/));
  });

  it('opens the AI panel and the provider dialog', async () => {
    await renderApp();
    fireEvent.click(screen.getByRole('button', { name: 'AI assistant' }));
    await screen.findByText(/Connect an AI/);
    fireEvent.click(screen.getByRole('button', { name: 'Add a provider…' }));
    await screen.findByText('AI providers', { selector: 'h2' });
  });
});
