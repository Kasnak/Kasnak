// Chinese, Japanese and Korean lettering (D-112): the font for a text, the groups of the font list,
// new text that takes the font by itself, and the hint for characters a font lacks.

import { afterEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { I18nextProvider } from 'react-i18next';
import * as Tooltip from '@radix-ui/react-tooltip';
import { defaultStitch, defaultTextSpec, newObject, type TextSpec } from '@kasnak/engine-api';
import { AppContext } from '../app/context';
import { createI18n } from '../i18n';
import { createMockEngine } from '../testing/mockEngine';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { PropertiesPanel } from '../components/panels/PropertiesPanel';
import { fontRows, type FontRow } from './FontPicker';
import { charGroup, markNewText } from './fonts';
import { fontScript, scriptFont, scriptLabel, scriptSample, startsRtl, textScripts } from './scripts';

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const FONTS = ['kasnak-sans', 'kasnak-script', 'kasnak-chinese-simplified', 'kasnak-chinese-traditional', 'kasnak-japanese', 'kasnak-korean', 'kasnak-arabic', 'kasnak-hebrew', 'kasnak-thai', 'kasnak-hindi'];

async function setup(text: string, isNew = false) {
  const o = newObject({ type: 'text', ...defaultTextSpec(), text }, defaultStitch('satin'), 0, 'Text');
  const base = createMockEngine().mock.getDesign();
  const engine = createMockEngine({ design: { ...base, objects: [o] }, settings: { [SETTINGS.firstRun]: true } });
  const store = createAppStore();
  const i18n = createI18n('en');
  const c = new Controller(engine, store, i18n);
  await c.init();
  store.setState({ fonts: { builtin: FONTS, system: [] } });
  if (isNew) markNewText(c, o.id);
  c.select([o.id]);
  await c.settled();
  const spec = () => store.getState().design!.objects[0].shape as TextSpec;
  return { c, store, engine, i18n, spec };
}

function show(s: Awaited<ReturnType<typeof setup>>) {
  render(
    <I18nextProvider i18n={s.i18n}>
      <AppContext.Provider value={{ controller: s.c, store: s.store, engine: s.engine }}>
        <Tooltip.Provider>
          <PropertiesPanel />
        </Tooltip.Provider>
      </AppContext.Provider>
    </I18nextProvider>,
  );
}

describe('Chinese, Japanese and Korean lettering', () => {
  it('finds the font that has the characters of a text', async () => {
    const { c } = await setup('A');
    const name = async (text: string, languages: string[] = ['en']) => ((await scriptFont(c, text, languages)) as { name: string } | null)?.name ?? null;
    expect(await name('Ayşe 2026')).toBeNull();
    expect(await name('さくら')).toBe('kasnak-japanese');
    expect(await name('사랑 LOVE')).toBe('kasnak-korean');
    expect(await name('爱')).toBe('kasnak-chinese-simplified');
    expect(await name('愛')).toBe('kasnak-chinese-traditional');
    expect(await name('繍')).toBe('kasnak-japanese');
    // A name all of them can write: the user's own language decides.
    expect(await name('山')).toBe('kasnak-chinese-simplified');
    expect(await name('山', ['ja-JP'])).toBe('kasnak-japanese');
    expect(await name('山', ['zh-TW'])).toBe('kasnak-chinese-traditional');
  });

  it('finds a font that has every letter of a Cyrillic, Greek or Vietnamese text (D-115)', async () => {
    const { c, store } = await setup('A');
    store.setState({ fonts: { builtin: [...FONTS, 'kasnak-serif'], system: [] } });
    const name = async (text: string) => ((await scriptFont(c, text, ['en'])) as { name: string } | null)?.name ?? null;
    expect(await name('Привет')).toBe('kasnak-sans');
    expect(await name('Ελλάδα')).toBe('kasnak-serif');
    expect(await name('Tiếng Việt')).toBeNull(); // none of these fonts has ế
  });

  it('knows the language of fonts and texts', () => {
    expect(fontScript('kasnak-japanese-brush')).toBe('japanese');
    expect(fontScript('kasnak-script')).toBeNull();
    expect([...textScripts('愛')]).toEqual(['chinese', 'japanese']);
    expect([...textScripts('愛してる')]).toEqual(['japanese']);
    expect(scriptSample('kasnak-korean-pen')).toBe('자수');
    expect(charGroup('愛')).toBe('cjk');
    expect(charGroup('ğ')).toBe('accented');
  });

  it('keeps these fonts in their own groups, and puts them first for a text in that language', () => {
    const rows: FontRow[] = FONTS.map((f) => ({ key: `b:${f}`, name: f, source: 'builtin', category: 'sans', script: fontScript(f) }));
    const names = (...a: Parameters<typeof fontRows>) => fontRows(...a).map((r) => r.name);
    expect(names(rows, 'all', '', [], 'Anna')).toEqual(['kasnak-sans', 'kasnak-script']);
    expect(names(rows, 'korean', '', [], 'Anna')).toEqual(['kasnak-korean']);
    expect(names(rows, 'all', 'japan', [], 'Anna')).toEqual(['kasnak-japanese']);
    expect(names(rows, 'all', '', ['b:kasnak-korean'], 'Anna')[0]).toBe('kasnak-korean');
    expect(names(rows, 'all', '', [], '사랑')).toEqual(['kasnak-korean', 'kasnak-sans', 'kasnak-script']);
    expect(names(rows, 'all', '', [], '愛').slice(0, 3)).toEqual(['kasnak-chinese-simplified', 'kasnak-chinese-traditional', 'kasnak-japanese']);
  });

  it('new text takes the font by itself, in one step with the text', async () => {
    const s = await setup('Text', true);
    show(s);
    fireEvent.change(screen.getByLabelText('Text'), { target: { value: 'さくら' } });
    await waitFor(() => expect(s.spec().font).toEqual({ source: 'builtin', name: 'kasnak-japanese' }));
    expect(s.spec().text).toBe('さくら');
    expect(s.spec().height_mm).toBe(13); // the smallest height of that font (new text has 10 mm)
    expect(screen.queryByText(/Use Kasnak Small/)).toBeNull();
    await act(() => s.c.undo().then(() => s.c.settled()));
    expect(s.spec()).toMatchObject({ text: 'Text', font: { name: 'kasnak-sans' } });
  });

  it('other text keeps its font and offers one that has the characters', async () => {
    const s = await setup('Love 사랑');
    show(s);
    const use = await screen.findByRole('button', { name: 'Use Kasnak Korean' });
    expect(screen.getByText(/does not have 사 랑/)).toBeTruthy();
    expect(s.spec().font).toMatchObject({ name: 'kasnak-sans' });
    fireEvent.click(use);
    await waitFor(() => expect(s.spec().font).toMatchObject({ name: 'kasnak-korean' }));
    await waitFor(() => expect(screen.queryByRole('button', { name: 'Use Kasnak Korean' })).toBeNull());
  });
});

describe('Arabic lettering (D-117)', () => {
  it('knows Arabic text and its font', async () => {
    const { c } = await setup('A');
    expect(((await scriptFont(c, 'بسم الله 786')) as { name: string } | null)?.name).toBe('kasnak-arabic');
    expect([...textScripts('شكرا')]).toEqual(['arabic']);
    expect(fontScript('kasnak-arabic-kufi')).toBe('arabic');
    expect(scriptSample('kasnak-arabic')).toBe('تطريز');
    expect(startsRtl('786 محمد Ali')).toBe(true);
    expect(startsRtl('Ali محمد')).toBe(false);
    expect(((await scriptFont(c, 'שלום')) as { name: string } | null)?.name).toBe('kasnak-hebrew');
    expect(scriptSample('kasnak-hebrew-serif')).toBe('רקמה');
    expect(startsRtl('2026 שלום')).toBe(true);
    expect(((await scriptFont(c, 'สวัสดี')) as { name: string } | null)?.name).toBe('kasnak-thai');
    expect(startsRtl('สวัสดี')).toBe(false);
    expect(((await scriptFont(c, 'नमस्ते')) as { name: string } | null)?.name).toBe('kasnak-hindi');
    expect(scriptSample('kasnak-hindi-bold')).toBe('कढ़ाई');
  });

  it('new Arabic text takes the Arabic font and is aligned to the right', async () => {
    const s = await setup('Text', true);
    show(s);
    const field = screen.getByLabelText('Text');
    expect(field.getAttribute('dir')).toBe('auto');
    fireEvent.change(field, { target: { value: 'شكرا' } });
    await waitFor(() => expect(s.spec().font).toEqual({ source: 'builtin', name: 'kasnak-arabic' }));
    expect(s.spec()).toMatchObject({ text: 'شكرا', align: 'right' });
    // Centred by the user, it stays centred while the name is typed on.
    fireEvent.click(screen.getByTitle('Centre'));
    await waitFor(() => expect(s.spec().align).toBe('center'));
    fireEvent.change(screen.getByLabelText('Text'), { target: { value: 'شكرا جزيلا' } });
    fireEvent.blur(screen.getByLabelText('Text'));
    await waitFor(() => expect(s.spec().text).toBe('شكرا جزيلا'));
    expect(s.spec().align).toBe('center');
  });

  it('new Hebrew text takes its font, is aligned right and gets room for its marks', async () => {
    const s = await setup('Text', true);
    show(s);
    fireEvent.change(screen.getByLabelText('Text'), { target: { value: 'שלום' } });
    await waitFor(() => expect(s.spec().font).toEqual({ source: 'builtin', name: 'kasnak-hebrew' }));
    expect(s.spec()).toMatchObject({ align: 'right', line_spacing: 1.7 });
  });

  it('new Thai text gets room for its marks and stays left to right', async () => {
    const s = await setup('Text', true);
    show(s);
    fireEvent.change(screen.getByLabelText('Text'), { target: { value: 'สวัสดี' } });
    await waitFor(() => expect(s.spec().font).toEqual({ source: 'builtin', name: 'kasnak-thai' }));
    expect(s.spec().line_spacing).toBe(2.4);
    expect(s.spec().align).not.toBe('right');
  });

  it('names the groups of the font list', () => {
    const t = createI18n('en').t;
    expect(scriptLabel(t, 'chinese')).toBe('Chinese');
    expect(scriptLabel(t, 'korean')).toBe('Korean');
    expect(scriptLabel(t, 'arabic')).toBe('العربية');
  });
});
