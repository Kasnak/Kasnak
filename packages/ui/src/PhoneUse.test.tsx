// The apps for phones and tablets (D-121), used with a finger: first start, typing, lists, lessons. What an
// on-screen keyboard and real taps do to the layout is tested in a browser and in the apps (tests/apps).

import { afterEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, createEvent, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { KasnakApp } from './KasnakApp';
import { watchKeyboard } from './app/device';
import { NumberField } from './components/common/controls';
import { NumberInput } from './components/common/NumberInput';
import { lessonsEn } from './lessons/i18n';
import { SETTINGS } from './store/controller';
import { createMockEngine, type MockEngineOptions } from './testing/mockEngine';

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

function touchPhone(width = 390, height = 844) {
  vi.stubGlobal('screen', { width, height, orientation: { type: width > height ? 'landscape-primary' : 'portrait-primary', addEventListener() {}, removeEventListener() {} } });
  vi.stubGlobal('innerWidth', width);
  vi.stubGlobal('matchMedia', (query: string) => ({ matches: /coarse|hover: none/.test(query), addEventListener() {}, removeEventListener() {} }));
}
const systemLanguage = (tag: string) => vi.spyOn(navigator, 'language', 'get').mockReturnValue(tag);

function open(opts: MockEngineOptions = {}) {
  const engine = createMockEngine({ platform: 'mobile', ...opts });
  render(<KasnakApp engine={engine} />);
  return engine;
}
const started = (opts: MockEngineOptions = {}) => open({ ...opts, settings: { [SETTINGS.firstRun]: true, ...opts.settings } });

// jsdom has no PointerEvent: a mouse event of that type carries the pointer's fields.
function finger(type: string, el: Element, x: number, y: number, at?: number) {
  const e = new MouseEvent(`pointer${type}`, { bubbles: true, cancelable: true, button: type === 'move' ? -1 : 0, clientX: x, clientY: y });
  Object.assign(e, { pointerId: 1, pointerType: 'touch' });
  if (at !== undefined) Object.defineProperty(e, 'timeStamp', { value: at });
  fireEvent(el, e);
}

async function addText() {
  await waitFor(() => expect(document.querySelector('[data-lesson="empty-text"]')).not.toBeNull());
  fireEvent.click(document.querySelector('[data-lesson="empty-text"]')!);
  return waitFor(() => {
    const area = document.querySelector<HTMLTextAreaElement>('.k-properties textarea');
    expect(area).not.toBeNull();
    return area!;
  });
}

describe('first start', () => {
  it('in English on a Turkish phone; Turkish is one tap away, and the choice is kept', async () => {
    systemLanguage('tr-TR');
    const engine = open();
    const welcome = await screen.findByRole('dialog', { name: 'Welcome to Kasnak' });
    fireEvent.click(within(welcome).getByRole('button', { name: 'Türkçe' }));
    await screen.findByRole('dialog', { name: /Hoş geldiniz|Kasnak/ });
    await waitFor(() => expect(engine.mock.settings.get(SETTINGS.language)).toBe('tr'));
    expect(within(screen.getByRole('dialog')).queryByRole('button', { name: 'Türkçe' })).toBeNull();
  });

  it('English stays the choice when the first screen is closed without one', async () => {
    systemLanguage('tr-TR');
    const engine = open();
    fireEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: 'Skip' }));
    await waitFor(() => expect(engine.mock.settings.get(SETTINGS.language)).toBe('en'));
  });

  it('a chosen language is never reset, and computers and the web follow the system', async () => {
    systemLanguage('tr-TR');
    started({ settings: { [SETTINGS.language]: 'de' } });
    await waitFor(() => expect(document.documentElement.lang).toBe('de'), { timeout: 5000 });
    for (const platform of ['desktop', 'web'] as const) {
      cleanup();
      open({ platform });
      await waitFor(() => expect(document.documentElement.lang).toBe('tr'), { timeout: 5000 });
      expect(within(await screen.findByRole('dialog')).queryByRole('button', { name: 'English' })).toBeNull();
    }
  });
});

describe('finishing a text', () => {
  it('has a Done button while typing, and speaks of Ctrl+Enter only with a real keyboard', async () => {
    touchPhone();
    const engine = createMockEngine({ platform: 'mobile', settings: { [SETTINGS.firstRun]: true } });
    let keyboard: (connected: boolean) => void = () => {};
    engine.host.onKeyboard = (listener) => {
      keyboard = listener;
      return () => {};
    };
    render(<KasnakApp engine={engine} />);
    const area = await addText();
    act(() => area.focus());
    fireEvent.change(area, { target: { value: 'Ada' } });
    expect(screen.queryByText(/Ctrl\+Enter/)).toBeNull();
    act(() => keyboard(true));
    expect(screen.getByText(/Ctrl\+Enter/)).toBeTruthy();
    act(() => keyboard(false));
    expect(screen.queryByText(/Ctrl\+Enter/)).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Done' }));
    expect(document.activeElement).not.toBe(area);
    expect(screen.queryByRole('button', { name: 'Done' })).toBeNull();
    await waitFor(() => expect(engine.mock.getDesign().objects[0].shape).toMatchObject({ type: 'text', text: 'Ada' }));
  });

  it('a tap on the canvas only finishes the text, also with the text tool still in hand', async () => {
    touchPhone();
    const engine = started();
    const area = await addText();
    act(() => area.focus());
    fireEvent.change(area, { target: { value: 'Ada' } });
    fireEvent.keyDown(window, { key: 't' });
    const canvas = screen.getByRole('application', { name: 'Design canvas' });
    finger('down', canvas, 60, 60);
    finger('up', canvas, 60, 60);
    await waitFor(() => expect(engine.mock.getDesign().objects[0].shape).toMatchObject({ text: 'Ada' }));
    expect(document.activeElement).not.toBe(area);
    expect(engine.mock.getDesign().objects).toHaveLength(1);
  });
});

describe('drawing by points', () => {
  it('two quick taps side by side are two points; twice on one spot ends the line', async () => {
    touchPhone();
    const engine = started();
    await waitFor(() => expect(document.querySelector('[data-lesson="empty-text"]')).not.toBeNull());
    fireEvent.click(document.querySelector('.k-gtab[data-group="lines"]')!);
    fireEvent.click(document.querySelector('.k-gtab-pop [data-tool="line"]')!);
    const canvas = document.querySelector('.k-canvas')!;
    const tap = (x: number, y: number) => { finger('down', canvas, x, y); finger('up', canvas, x, y); };
    const twice = (x: number, y: number) => fireEvent.dblClick(canvas, { clientX: x, clientY: y });
    const lines = () => engine.mock.getDesign().objects.length;
    tap(100, 300);
    tap(160, 340);
    twice(160, 340); // Android says so of any two quick taps
    await act(async () => {});
    expect(lines()).toBe(0);
    tap(200, 300);
    tap(203, 302);
    twice(203, 302);
    await waitFor(() => expect(lines()).toBe(1));
  });
});

describe('rows that show when they are pointed at', () => {
  // iOS points with the tap: a button that appears then swallows the tap, so with a finger it has to be there before
  it('have no buttons that appear only then', async () => {
    const { readFileSync } = await vi.importActual<{ readFileSync(file: string, as: 'utf8'): string }>('node:fs'); // vitest empties imported styles
    const css = readFileSync('src/styles/index.css', 'utf8');
    const target = (selector: string) => selector.trim().split(/\s+/).at(-1)!;
    const rules = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].filter((m) => /(^|[\s;])(opacity: 1|visibility: visible|display: (?!none))/.test(m[2])).flatMap((m) => m[1].split(','));
    const pointed = rules.filter((r) => /:hover\s+\S/.test(r)).map(target);
    const finger = rules.filter((r) => r.includes('[data-k-finger]')).map(target);
    expect(pointed.length).toBeGreaterThan(4);
    // the cards of the sewing order show theirs once they are selected
    expect(pointed.filter((t) => !finger.includes(t) && t !== '.k-seq-actions')).toEqual([]);
  });

  it('do not change under a finger: an iPhone swallows a tap that changes the page', async () => {
    touchPhone();
    started();
    fireEvent.keyDown(document.body, { key: 'k', ctrlKey: true });
    const rows = await waitFor(() => {
      const found = document.querySelectorAll('.k-palette-item');
      expect(found.length).toBeGreaterThan(2);
      return found;
    });
    const enter = (pointerType: string) => fireEvent(rows[2], Object.assign(new MouseEvent('pointerover', { bubbles: true }), { pointerType }));
    enter('touch');
    expect(rows[2].getAttribute('aria-selected')).toBe('false');
    enter('mouse');
    expect(rows[2].getAttribute('aria-selected')).toBe('true');
  });
});

describe('leaving the app', () => {
  it('a word that is still in its box goes into the design, for the phone may close the app', async () => {
    touchPhone();
    const engine = started();
    const box = await addText();
    fireEvent.change(box, { target: { value: 'Ada' } });
    vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
    act(() => void document.dispatchEvent(new Event('visibilitychange')));
    await waitFor(() => expect(engine.mock.getDesign().objects[0]!.shape).toMatchObject({ text: 'Ada' }));
    await waitFor(() => expect(engine.mock.autosaves.length).toBeGreaterThan(1));
  });
});

describe('lists', () => {
  it('the font list opens without the keyboard on touch, and ready to type on a computer', async () => {
    for (const touch of [true, false]) {
      cleanup();
      vi.unstubAllGlobals();
      if (touch) touchPhone();
      started({ platform: touch ? 'mobile' : 'desktop' });
      await addText();
      fireEvent.click(screen.getByRole('button', { name: /^Font: / }));
      await screen.findByRole('listbox', { name: 'Font' });
      expect(document.activeElement?.tagName === 'INPUT').toBe(!touch);
    }
  });

  it('a finger scrolls the sewing order; held first, it moves the card', async () => {
    touchPhone();
    const engine = started();
    await addText();
    fireEvent.click((await screen.findAllByRole('button', { name: 'Duplicate' }))[0]);
    await waitFor(() => expect(engine.mock.getDesign().objects).toHaveLength(2));
    fireEvent.click(document.querySelectorAll('.k-sheetbar button')[1]);
    const cards = await waitFor(() => {
      const all = [...document.querySelectorAll('.k-seq-card')];
      expect(all).toHaveLength(2);
      return all;
    });
    cards.forEach((card, i) => (card.getBoundingClientRect = () => new DOMRect(i * 120, 0, 112, 60)));
    const ids = () => engine.mock.getDesign().objects.map((o) => o.id);
    const before = ids();
    finger('down', cards[1], 170, 30, 1000);
    finger('move', cards[1], 100, 30, 1050);
    finger('move', cards[1], 5, 30, 2000);
    finger('up', cards[1], 5, 30, 2010);
    expect(document.querySelector<HTMLElement>('.k-sequence-strip')!.scrollLeft).toBe(165);
    expect(ids()).toEqual(before);
    finger('down', cards[1], 170, 30, 3000);
    finger('move', cards[1], 5, 30, 3400);
    finger('up', cards[1], 5, 30, 3410);
    await waitFor(() => expect(ids()).toEqual([before[1], before[0]]));
  });
});

describe('sliders', () => {
  it('a finger that scrolls the panel instead takes the previewed value back', () => {
    const commit = vi.fn(), preview = vi.fn();
    const { rerender } = render(<NumberField label="Overlap" value={2} min={0} max={10} slider onPreview={preview} onCommit={commit} />);
    const slider = screen.getByRole<HTMLInputElement>('slider');
    fireEvent.change(slider, { target: { value: '8' } });
    expect(preview).toHaveBeenLastCalledWith(8);
    rerender(<NumberField label="Overlap" value={8} min={0} max={10} slider onPreview={preview} onCommit={commit} />); // the owner of the value followed
    finger('cancel', slider, 0, 0);
    expect(preview).toHaveBeenLastCalledWith(2);
    fireEvent.blur(slider);
    expect(commit).not.toHaveBeenCalled();
    fireEvent.change(slider, { target: { value: '5' } });
    finger('up', slider, 0, 0);
    expect(commit.mock.calls).toEqual([[5]]);
  });
});

describe('the on-screen keyboard', () => {
  it('is known by the height of the window, not by the focus', async () => {
    touchPhone();
    const field = document.body.appendChild(document.createElement('textarea'));
    const height = (px: number) => {
      vi.stubGlobal('innerHeight', px);
      window.dispatchEvent(new Event('resize'));
    };
    const isOpen = () => 'kKeyboard' in document.documentElement.dataset;
    height(844);
    const stop = watchKeyboard();
    field.focus();
    expect(isOpen()).toBe(false); // it has not come yet
    height(500);
    expect(isOpen()).toBe(true);
    field.blur();
    expect(isOpen()).toBe(true); // it is still on its way out: nothing may move under the finger
    const touch = (touches: object[]) => window.dispatchEvent(Object.assign(new Event('touchstart'), { touches }));
    touch([{}]);
    height(844);
    expect(isOpen()).toBe(true); // gone, but the finger still presses
    touch([]);
    await waitFor(() => expect(isOpen()).toBe(false));
    height(500);
    expect(isOpen()).toBe(false); // a smaller window without a text field
    height(844);
    field.focus();
    height(500);
    touch([{}]);
    field.blur();
    height(844);
    await waitFor(() => expect(isOpen()).toBe(false), { timeout: 2000 }); // nobody said that the finger has left
    stop();
    field.remove();
  });

  it('a field the finger leaves keeps nothing selected, or the Copy bar of Android stays on the screen', () => {
    touchPhone();
    document.body.innerHTML = '<input value="1600"><div class="k-field"><textarea>Ada</textarea><button>Characters</button></div><button>Other</button>';
    const [input, text] = [document.querySelector('input')!, document.querySelector('textarea')!];
    const [characters, other] = document.querySelectorAll('button');
    const left = (el: HTMLInputElement | HTMLTextAreaElement) => el.value.slice(el.selectionStart!, el.selectionEnd!);
    const stop = watchKeyboard();
    input.focus();
    input.select();
    fireEvent.mouseDown(input);
    expect(left(input)).toBe('1600'); // a tap on the field itself
    fireEvent.mouseDown(other!);
    expect(left(input)).toBe('');
    text.focus();
    text.select();
    fireEvent.mouseDown(characters!);
    expect(left(text)).toBe('Ada'); // the character takes the place of the word
    fireEvent.mouseDown(other!);
    expect(left(text)).toBe('');
    stop();
    document.body.innerHTML = '';
  });

  it('a tap that ends the typing presses only what the finger touched, not a button that has moved under it', () => {
    const stop = watchKeyboard();
    const pressed = vi.fn();
    render(
      <>
        <textarea aria-label="Text" />
        <div role="application" data-testid="canvas" tabIndex={0} onPointerDown={(e) => e.currentTarget.focus()} />
        <button onClick={pressed}>
          <i data-testid="icon" />
          <span>Duplicate</span>
        </button>
      </>,
    );
    const tap = (from: Element, to: Element) => {
      const down = createEvent.pointerDown(from);
      Object.defineProperty(down, 'pointerType', { value: 'touch' });
      fireEvent(from, down);
      fireEvent.touchStart(from, { touches: [{}] });
      fireEvent.touchEnd(from, { touches: [] });
      fireEvent.click(to);
    };
    const words = screen.getByText('Duplicate');
    screen.getByRole('textbox').focus();
    tap(screen.getByTestId('canvas'), words);
    expect(pressed).not.toHaveBeenCalled();
    screen.getByRole('textbox').focus();
    tap(screen.getByTestId('icon'), words); // both parts of the button
    expect(pressed).toHaveBeenCalledTimes(1);
    act(() => (document.activeElement as HTMLElement).blur());
    tap(screen.getByTestId('canvas'), words); // nobody types: as always
    expect(pressed).toHaveBeenCalledTimes(2);
    screen.getByRole('textbox').focus();
    tap(words, screen.getByRole('textbox')); // the button has moved away under the finger
    expect(pressed).toHaveBeenCalledTimes(3);
    screen.getByRole('textbox').focus();
    document.elementFromPoint = () => words;
    tap(screen.getByTestId('canvas'), words); // just beside the button, and the phone gives it the tap
    expect(pressed).toHaveBeenCalledTimes(4);
    Reflect.deleteProperty(document, 'elementFromPoint');
    stop();
  });

  it('a number below zero can be typed on an iPhone, whose number pad has no minus', () => {
    const agent = vi.spyOn(navigator, 'userAgent', 'get');
    const keyboard = (min?: number) => {
      cleanup();
      render(<NumberInput ariaLabel="Place" value={3} min={min} onCommit={() => {}} />);
      return screen.getByRole('spinbutton').getAttribute('inputmode');
    };
    agent.mockReturnValue('Mozilla/5.0 (iPhone; CPU iPhone OS 26_0 like Mac OS X)');
    expect([keyboard(), keyboard(-180), keyboard(0)]).toEqual(['text', 'text', 'decimal']);
    agent.mockReturnValue('Mozilla/5.0 (Linux; Android 14)');
    expect(keyboard()).toBe('decimal');
  });

  it('on an iPhone says that no real keyboard is in use, which iOS itself gets wrong', () => {
    touchPhone();
    const view = Object.assign(new EventTarget(), { offsetTop: 0, height: 844, scale: 1 });
    vi.stubGlobal('visualViewport', view);
    vi.stubGlobal('innerHeight', 844);
    const field = document.body.appendChild(document.createElement('textarea'));
    const onScreen = vi.fn();
    const stop = watchKeyboard(onScreen);
    field.focus();
    view.height = 780; // only the bar of a real keyboard
    view.dispatchEvent(new Event('resize'));
    expect(onScreen).not.toHaveBeenCalled();
    view.height = 500;
    view.dispatchEvent(new Event('resize'));
    expect(onScreen).toHaveBeenCalled();
    expect(document.documentElement.style.getPropertyValue('--k-keyboard')).toBe('344px');
    // iOS pushes the whole page up for a field further down: it is put back, the app ends above the keyboard
    const scroll = vi.spyOn(window, 'scrollTo').mockImplementation(() => {});
    view.offsetTop = 200;
    view.dispatchEvent(new Event('scroll'));
    expect(scroll).toHaveBeenCalledWith(0, 0);
    // the number keys: the window is shorter, and the page a little too low
    scroll.mockClear();
    vi.stubGlobal('innerHeight', 500);
    view.offsetTop = -26;
    view.dispatchEvent(new Event('scroll'));
    expect(scroll).toHaveBeenCalledWith(0, 0);
    stop();
    field.remove();
  });

  it('brings the field into view when the window gets shorter, and leaves it where a finger scrolls it', () => {
    touchPhone();
    vi.useFakeTimers();
    vi.stubGlobal('innerHeight', 844);
    const field = document.body.appendChild(document.createElement('textarea'));
    const shown = (field.scrollIntoView = vi.fn());
    const stop = watchKeyboard();
    field.focus();
    const event = (type: string) => { window.dispatchEvent(new Event(type)); vi.advanceTimersByTime(400); };
    vi.stubGlobal('innerHeight', 480);
    event('resize');
    expect(shown).toHaveBeenCalledTimes(1);
    expect(shown).toHaveBeenCalledWith({ block: 'nearest' });
    event('resize');
    expect(shown).toHaveBeenCalledTimes(1);
    stop();
    field.remove();
    vi.useRealTimers();
  });
});

describe('lessons', () => {
  it('say nothing a finger cannot do', () => {
    const mouse = /click|ctrl|hover|point at|press delete|right-click|on the (left|right)\b|at the bottom shows/i;
    for (const lesson of ['first', 'shapes', 'picture', 'fabric'] as const)
      for (const [id, step] of Object.entries(lessonsEn[lesson].steps) as [string, { body: string; body_touch?: string }][])
        expect(step.body_touch ?? step.body, `${lesson}.${id}`).not.toMatch(mouse);
  });

  it('on a phone a step opens the panel it is about', async () => {
    touchPhone();
    const engine = started();
    await addText();
    const there = (selector: string) =>
      waitFor(() => {
        const found = document.querySelector(selector);
        expect(found, selector).not.toBeNull();
        return found!;
      });
    fireEvent.click(await there('.k-selbar-quick [aria-label="Duplicate"]')); // the order step needs two
    await waitFor(() => expect(engine.mock.getDesign().objects).toHaveLength(2));
    fireEvent.keyDown(document.body, { key: 'k', ctrlKey: true });
    fireEvent.change(await there('.k-palette input'), { target: { value: lessonsEn.menu } });
    fireEvent.click(await there('[id="k-cmd-help.lessons"]'));
    fireEvent.click(await screen.findByRole('button', { name: `Start: ${lessonsEn.fabric.title}` }));
    const at = (title: string) => waitFor(() => expect(document.querySelector('.k-lesson h3')?.textContent).toBe(title));
    const sheet = (n: number) => document.querySelectorAll('.k-sheetbar button')[n].getAttribute('aria-expanded');
    await at(lessonsEn.fabric.steps.machine.title);
    await waitFor(() => expect(document.querySelector('[data-lesson-target]')?.getAttribute('data-group')).toBe('design.machine'));
    expect(document.querySelector('.k-lesson-text')?.textContent).toMatch(/^Look under/);
    // opening a system list is not yet a choice: the step waits until the list is left
    const list = await waitFor(() => document.querySelector<HTMLSelectElement>('[data-group="design.machine"] .k-group-body select')!);
    act(() => list.focus());
    await new Promise((r) => setTimeout(r, 700));
    expect(document.querySelector('.k-lesson h3')?.textContent).toBe(lessonsEn.fabric.steps.machine.title);
    act(() => list.blur());
    await at(lessonsEn.fabric.steps.fabric.title);
    fireEvent.click(screen.getByRole('button', { name: lessonsEn.card.skip }));
    await at(lessonsEn.fabric.steps.order.title);
    await waitFor(() => expect(sheet(1)).toBe('true'));
  });
});
