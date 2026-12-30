// What the owner found on the first try of the Android app (2026-12-29): each one must stay fixed.
import { sleep, until } from '../page.mjs';
import { addText, command, design, draw, emptySpot, intoEditor, onlyText, stitches } from '../steps.mjs';
import { equal, ok } from '../page.mjs';

/** Places next to the text box that a finger can reach while the keyboard is open. */
const outside = { 'the canvas': '.k-canvas-wrap', 'the top bar': '.k-topbar', 'an empty spot of the panel': '.k-properties' };

export default [
  {
    name: 'The first start is in English, and Turkish is one tap away',
    start: { language: 'tr-TR' },
    async run(app) {
      equal(await app.ev(`document.documentElement.lang`), 'en', 'language of the first screen');
      await until('the welcome window in English', () => app.has(/^Welcome to Kasnak$/, 'h2'), 30000);
      ok(await app.has(/./, '[role=dialog] select'), 'the list of languages is on the first screen');
      await app.press(/^Türkçe$/);
      await until('Turkish', () => app.ev(`document.documentElement.lang === 'tr'`));
      await app.press(/^Atla/, '.k-modal-footer button');
      await sleep(800);
      await app.again();
      equal(await app.ev(`document.documentElement.lang`), 'tr', 'language after a restart');
      ok(!(await app.ev(`!!document.querySelector('.k-welcome')`)), 'the first screen comes once');
    },
  },
  {
    name: 'Skipping the first screen keeps English',
    start: { language: 'tr-TR' },
    async run(app) {
      await intoEditor(app);
      await sleep(500);
      await app.again();
      equal(await app.ev(`document.documentElement.lang`), 'en', 'language after a restart');
    },
  },
  ...Object.entries(outside).map(([place, where]) => ({
    name: `A tap on ${place} finishes the text and does nothing else`,
    async run(app) {
      await intoEditor(app);
      await addText(app, 'Ada');
      ok(await app.typing(), 'the text box has the focus');
      if (!(await app.box(where)).h) return 'makes room while typing sideways';
      const spot = await emptySpot(app, where).catch(() => null);
      if (!spot) return 'no room for a finger beside the text';
      await app.tap(...spot);
      await sleep(700);
      ok(!(await app.typing()), 'the text box lost the focus');
      onlyText(await design(app), 'Ada');
      ok(!(await app.ev(`!!document.querySelector('.k-popover, [role=dialog], .k-menu')`)), 'no menu or window opened');
    },
  })),
  {
    name: 'A slow tap on the canvas sideways presses none of the bars that come back',
    on: ['browser'], // on a device a slow tap is soon a long one
    sideways: true,
    async run(app) {
      await intoEditor(app);
      await addText(app, 'Ada');
      const [x, y] = await emptySpot(app, '.k-canvas-wrap');
      await app.touch('touchStart', [{ x, y }]);
      await sleep(350);
      await app.settle(); // the keyboard goes while the finger is still down
      await app.touch('touchEnd', []);
      await until('the top bar', async () => (await app.box('.k-topbar')).h > 0);
      onlyText(await design(app), 'Ada');
    },
  },
  {
    name: 'The Done button finishes the text',
    async run(app) {
      await intoEditor(app);
      await addText(app, 'Ada');
      await app.press(/^Done$/);
      await until('the text to be finished', async () => !(await app.typing()));
      ok(!(await app.has(/^Done$/)), 'the button is gone');
      onlyText(await design(app), 'Ada');
      ok((await stitches(app)) > 100, 'the text has stitches');
    },
  },
  {
    name: 'Ctrl+Enter is spoken of only while a keyboard is connected',
    keyboard: true,
    async run(app) {
      await intoEditor(app);
      await addText(app, 'Ada');
      const hint = () => app.ev(`/Ctrl\\+Enter/.test(document.querySelector('.k-properties').innerText)`);
      ok(!(await hint()), 'no hint without a keyboard');
      await app.keyboard(true);
      await until('the hint', hint);
      await app.key('Enter', { ctrl: true });
      onlyText(await design(app), 'Ada');
      await app.keyboard(false);
      await until('the hint to go', async () => !(await hint()));
    },
  },
  {
    name: 'The font list opens on the screen, scrolls, and takes the keyboard only for the search',
    async run(app) {
      await intoEditor(app);
      await addText(app, 'Ada');
      await app.press(/^Done$/);
      const before = (await design(app)).objects[0].shape.font;
      await app.press(/^Font: /);
      await sleep(600);
      ok(!(await app.typing()), 'the search field did not take the focus');
      const seen = () => app.look(/./, '.k-lt-font-popover [role=option]').then((l) => l.filter((e) => e.ok));
      const inside = async () => {
        const l = await app.box('.k-lt-font-popover');
        const [w, h] = await app.ev(`[innerWidth, window.visualViewport.height]`);
        ok(l.x >= 0 && l.y >= 0 && l.x + l.w <= w + 1 && l.y + Math.min(l.h, 10) <= h, `the list is on the screen (${JSON.stringify(l)} in ${w}x${h})`);
      };
      await inside();
      const first = (await seen()).map((e) => e.name);
      ok(first.length >= 2, `at least two fonts to see (${first.length})`);
      const list = await app.box('.k-lt-font-popover [role=listbox]');
      await app.drag(list.x + list.w / 2, list.y + list.h * 0.85, list.x + list.w / 2, list.y + 5);
      await sleep(900);
      ok((await seen()).at(-1).name !== first.at(-1), 'a finger scrolls the list');

      await app.press(/./, '.k-lt-font-search');
      await sleep(500);
      ok(await app.typing(), 'the search field takes the focus when tapped');
      await app.type('Brush');
      await sleep(500);
      await inside();
      ok((await seen()).length >= 1, 'a font to see above the keyboard');
      await app.shot(`${app.shots}-search.png`);
      await app.press(/^Kasnak Brush/, '.k-lt-font-popover [role=option]');
      await until('the font', async () => (await design(app)).objects[0].shape.font !== before);
      ok(!(await app.ev(`!!document.querySelector('.k-lt-font-popover')`)), 'the list closes');
    },
  },
  {
    name: 'The Copy bar of Android goes when the finger leaves a field, and stays away after a save',
    on: ['android'],
    upright: true,
    async run(app) {
      const bar = async () => { await sleep(1500); return app.nodes().some((v) => /^(Copy|Select all)$/.test(v.text)); };
      const number = (name, where) => app.press(name, `${where} input:not([type=range])`);
      await intoEditor(app);
      await draw(app);
      ok(await command(app, 'file.exportPng'), 'the window for a picture');
      await number(/^Width$/, '.k-modal');
      ok(await bar(), 'a number that is tapped has the bar'); // so a missing one below means something
      await app.press(/^Transparent background$/, '.k-modal .k-switch');
      ok(!(await bar()), 'no bar after a tap on a switch');
      await number(/^Width$/, '.k-modal');
      await app.write('400');
      await app.key('Enter');
      await app.press(/^Export PNG$/, '.k-modal-footer button');
      await app.confirmSave();
      await until('the picture', () => app.savedFile('.png'));
      ok(!(await bar()), 'no bar after the save');

      if (app.device === 'phone') await app.press(/^Properties$/, '.k-sheetbar button');
      await number(/^Stitch length$/, '.k-properties');
      await sleep(1500);
      const c = await app.box('.k-canvas');
      await app.tap(c.x + c.w * 0.1, c.y + c.h * 0.25);
      ok(!(await bar()), 'no bar after a tap on the canvas');
    },
  },
];
