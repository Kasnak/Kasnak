// A tablet or phone with a real keyboard: the shortcuts do what they say, and the on-screen keyboard stays away.
import { equal, ok, sleep, until } from '../page.mjs';
import { addText, design, draw, intoEditor } from '../steps.mjs';

const objects = async (app) => (await design(app)).objects;

export default [
  {
    name: 'Shortcuts of a real keyboard change the design',
    keyboard: true,
    upright: true,
    async run(app) {
      await intoEditor(app);
      await draw(app);
      await app.keyboard(true);
      const c = await app.box('.k-canvas');
      await app.tap(c.x + c.w * 0.45, c.y + c.h * 0.4); // the canvas takes the keys
      const faults = [];
      const count = (n) => async () => (await objects(app)).length === n;
      const check = async (what, keys, effect) => {
        for (const [key, mod] of keys) await app.key(key, mod);
        await until(what, effect, 4000).catch(() => faults.push(what));
      };
      const ctrl = { ctrl: true };
      await check('Ctrl+D duplicates', [['d', ctrl]], count(2));
      await check('Ctrl+Z takes it back', [['z', ctrl]], count(1));
      await check('Ctrl+Shift+Z brings it again', [['z', { ctrl: true, shift: true }]], count(2));
      await check('Ctrl+A and Delete empty the hoop', [['a', ctrl], ['Delete']], count(0));
      await check('Ctrl+Z brings everything back', [['z', ctrl]], count(2));
      await check('Ctrl+A, Ctrl+C, Ctrl+V double it', [['a', ctrl], ['c', ctrl], ['v', ctrl]], count(4));
      await check('Ctrl+X cuts', [['x', ctrl]], count(2));
      await check('Ctrl+K opens the command search', [['k', ctrl]], () => app.ev(`!!document.querySelector('.k-palette')`));
      await check('Escape closes it', [['Escape']], () => app.ev(`!document.querySelector('.k-palette')`));
      await check('Ctrl+E opens the export window', [['e', ctrl]], () => app.ev(`!!document.querySelector('[role=dialog]')`));
      await check('Escape closes that too', [['Escape']], () => app.ev(`!document.querySelector('[role=dialog]')`));
      equal(faults, [], 'what did not work');
      await app.keyboard(false);
    },
  },
  {
    name: 'With a real keyboard, typing leaves the whole screen to the app',
    keyboard: true,
    async run(app) {
      await intoEditor(app);
      await app.keyboard(true);
      const full = await app.ev(`visualViewport.height`);
      await addText(app, 'Ada');
      ok((await app.ev(`visualViewport.height`)) > full - 100, 'no on-screen keyboard');
      ok(!(await app.ev(`'kKeyboard' in document.documentElement.dataset`)), 'the bars stay');
      await app.key('Enter');
      await app.type('Kaya');
      await app.key('Enter', { ctrl: true });
      equal((await objects(app)).map((o) => o.shape.text), ['Ada\nKaya'], 'Enter starts a line, Ctrl+Enter finishes');
      await app.keyboard(false);
    },
  },
  {
    name: 'A keyboard that is unplugged while typing loses nothing',
    keyboard: true,
    upright: true,
    async run(app) {
      await intoEditor(app);
      await app.keyboard(true);
      await addText(app, 'Ada');
      await app.keyboard(false);
      await sleep(500);
      equal(await app.ev(`document.querySelector('.k-properties textarea').value`), 'Ada', 'the text box');
      await app.press(/^Done$/);
      await until('the text', async () => (await objects(app))[0].shape.text === 'Ada');
    },
  },
];
