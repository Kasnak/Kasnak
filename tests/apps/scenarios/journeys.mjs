// Whole journeys and rough handling: the phone turns, the app goes to the background or is closed by the system.
import { equal, ok, sleep, until } from '../page.mjs';
import { addText, command, design, draw, intoEditor, stitches } from '../steps.mjs';

/** What a design is, without the numbers every object gets anew. */
const content = async (app) => JSON.stringify((await design(app)).objects.map(({ id, ...o }) => o));
const objects = async (app) => (await design(app)).objects.length;
const undo = async (app) => { await app.press(/^Undo/); await sleep(300); };

/** One word per script, and the least stitches it must give in Kasnak's own fonts. */
const WORDS = { Latin: 'Ada', 'Turkish letters': 'Işığ', Cyrillic: 'Привет', Greek: 'Καλά', Vietnamese: 'Đẹp', Arabic: 'سلام', Hebrew: 'שלום', Hindi: 'नमस्ते', Thai: 'สวัสดี', Japanese: '刺繍', Korean: '자수', Chinese: '刺绣' };

export default [
  {
    name: 'A tap on a bar above the canvas closes the menu',
    async run(app) {
      await intoEditor(app);
      await addText(app, 'Ada');
      await app.press(/^Done$/);
      if (await app.has(/^Properties$/, '.k-sheetbar [aria-expanded=true]')) await app.press(/^Properties$/, '.k-sheetbar button'); // the bar waits for the panel to close
      await app.press(/^(Main )?menu$/i);
      await until('the menu', () => app.has(/./, '[role=menuitem]'));
      // an empty spot of the bar: its buttons take the tap for themselves
      const [x, y] = await app.ev(`(() => {
        for (const bar of document.querySelectorAll('.k-tool-options *, .k-tool-options')) {
          const r = bar.getBoundingClientRect();
          for (let y = r.top + 1; y < r.bottom; y += 3) for (let x = r.left + 1; x < r.right; x += 3) {
            const at = document.elementFromPoint(x, y);
            const menu = [-24, 24].some((d) => document.elementFromPoint(x + d, y)?.closest('[role=menu]') || document.elementFromPoint(x, y + d)?.closest('[role=menu]')); // Android gives a tap to a control beside it
            if (!menu && at?.closest('.k-tool-options') && !at.closest('button, input, label, select, [tabindex="0"]:not(.k-canvas)')) return [x, y];
          }
        }
      })()`);
      await app.tap(x, y);
      await until('the menu to close', async () => !(await app.has(/./, '[role=menuitem]')));
      equal((await design(app)).objects.length, 1, 'nothing else happened');
    },
  },
  {
    name: 'A design made by finger comes back after the system closed the app',
    async run(app) {
      await intoEditor(app);
      await draw(app);
      await addTextToDesign(app, 'Ada');
      const [before, sewn] = [await content(app), await stitches(app)];
      await app.home?.();
      await sleep(3000); // the app keeps unsaved work within two seconds
      await app.again();
      if (app.kind !== 'browser') { // a browser page that was only reloaded carries on without asking
        await app.press(/^Restore$/, '[role=dialog] button');
      }
      await until('the design', async () => (await objects(app)) === 2);
      equal(await content(app), before, 'the design');
      await until('its stitches', async () => (await stitches(app)) === sewn);
    },
  },
  {
    name: 'Unsaved work that is not wanted stays away',
    on: ['android', 'ios'],
    async run(app) {
      await intoEditor(app);
      await draw(app);
      await sleep(3000);
      await app.again();
      await app.press(/^Discard$/, '[role=dialog] button');
      await sleep(1000);
      equal(await objects(app), 0, 'objects after Discard');
      await app.again();
      ok(!(await app.has(/^Restore$/, '[role=dialog] button')), 'it is not offered a second time');
    },
  },
  {
    name: 'In the background and back: the same design, and drawing goes on',
    on: ['android', 'ios'],
    async run(app) {
      await intoEditor(app);
      await draw(app);
      const before = await content(app);
      for (let i = 0; i < 3; i++) { await app.home(); await app.front(); }
      equal(await content(app), before, 'the design');
      await draw(app, 'tool.ellipse', [0.55, 0.55, 0.8, 0.75]);
      equal(await objects(app), 2, 'objects');
    },
  },
  {
    name: 'Leaving in the middle of a text keeps what was typed',
    on: ['android', 'ios'],
    async run(app) {
      await intoEditor(app);
      await addText(app, 'Ada');
      await app.home();
      await app.front();
      equal((await design(app)).objects.map((o) => o.shape.text), ['Ada'], 'the text');
    },
  },
  {
    name: 'Turning the phone while typing keeps the text',
    async run(app) {
      await intoEditor(app);
      await addText(app, 'Ada');
      await app.rotate();
      equal(await app.ev(`document.activeElement.value`), 'Ada', 'the text box after the turn');
      await until('the text box to be in sight', () => app.has(/./, '.k-properties textarea')); // a slow device lays the page out late
      await app.press(/^Done$/);
      await until('the text to be finished', async () => !(await app.typing()));
      equal((await design(app)).objects.map((o) => o.shape.text), ['Ada'], 'after one turn');
      await app.rotate();
      equal((await design(app)).objects.map((o) => o.shape.text), ['Ada'], 'after two turns');
      ok((await stitches(app)) > 100, 'the text has stitches');
    },
  },
  {
    name: 'Turning the phone in the middle of a drawing leaves no half shape',
    on: ['browser', 'android'], // the simulator makes a drag in one piece
    async run(app) {
      await intoEditor(app);
      ok(await command(app, 'tool.rect'), 'the tool');
      const c = await app.box('.k-canvas');
      const [x, y] = [c.x + c.w * 0.3, c.y + c.h * 0.3];
      await app.touch('touchStart', [{ x, y }]);
      for (let i = 1; i < 6; i++) await app.touch('touchMove', [{ x: x + i * 12, y: y + i * 12 }]);
      await app.rotate();
      await app.touch('touchEnd', []).catch(() => {}); // the system may have ended it
      await sleep(500);
      const left = await objects(app);
      ok(left <= 1, `at most the one shape (${left})`);
      await draw(app, 'tool.ellipse', [0.35, 0.35, 0.6, 0.6]);
      equal(await objects(app), left + 1, 'the next shape');
    },
  },
  {
    name: 'Windows stay usable when the phone turns',
    async run(app) {
      await intoEditor(app);
      await draw(app);
      const faults = [];
      for (const id of ['file.export', 'help.settings', 'help.shortcuts', 'help.about']) {
        ok(await command(app, id), id);
        for (let turn = 0; turn < 2; turn++) {
          await app.rotate();
          const w = await app.ev(`(() => { const r = document.querySelector('[role=dialog]')?.getBoundingClientRect(); return r && [r.left, r.top, innerWidth - r.right, innerHeight - r.bottom].map(Math.round); })()`);
          if (!w || w.some((v) => v < -1)) faults.push(`${id}: ${w ? `outside the screen by ${w}` : 'closed itself'}`);
        }
        await app.press(/^(Close|Cancel)/, '[role=dialog] button').catch((e) => faults.push(`${id}: ${e.message}`));
        await until('the window to close', () => app.ev(`!document.querySelector('[role=dialog]')`));
      }
      equal(faults, [], 'faults');
    },
  },
  {
    name: 'Ten steps back and ten forward give the same design',
    upright: true,
    async run(app) {
      await intoEditor(app);
      const steps = [await content(app)];
      const did = async (what, f) => { await f(); await until(what, async () => (await content(app)) !== steps.at(-1)); await sleep(300); steps.push(await content(app)); };
      await did('a rectangle', () => draw(app));
      await did('a circle', () => draw(app, 'tool.ellipse', [0.5, 0.55, 0.8, 0.75]));
      await did('a copy', () => app.press(/^Duplicate$/));
      await did('moved to the front', () => command(app, 'arrange.orderStart'));
      await did('one less', () => command(app, 'edit.delete'));
      await did('all moved', async () => { await command(app, 'edit.selectAll'); await command(app, 'edit.duplicate'); });
      for (let i = steps.length - 2; i >= 0; i--) { await undo(app); equal(await content(app), steps[i], `undo to step ${i}`); }
      for (let i = 1; i < steps.length; i++) { await app.press(/^Redo/); await sleep(300); equal(await content(app), steps[i], `redo to step ${i}`); }
    },
  },
  {
    name: 'Words in twelve scripts become stitches',
    upright: true,
    async run(app) {
      await intoEditor(app);
      const faults = [];
      await addText(app, 'x');
      for (const [script, word] of Object.entries(WORDS)) {
        await app.press(/./, '.k-properties textarea');
        await app.write(word);
        await app.press(/^Done$/);
        const text = await until(script, async () => { const [o] = (await design(app)).objects; return o.shape.text === word && o; }).catch(() => null);
        if (!text) { faults.push(`${script}: not taken over`); continue; }
        await sleep(600);
        const n = await stitches(app);
        if (n < 60 * [...word].length) faults.push(`${script}: only ${n} stitches`);
        const missing = await app.ev(`/missing|no letter|cannot sew|not in this font/i.test(document.querySelector('.k-properties').innerText)`);
        if (missing) faults.push(`${script}: the panel says letters are missing`);
      }
      equal(faults, [], 'faults');
    },
  },
  {
    name: 'A long text on three lines stays quick and whole',
    async run(app) {
      await intoEditor(app);
      const text = Array(3).fill('Kasnak ile nakış').join('\n');
      await addText(app, text);
      const began = Date.now();
      await app.press(/^Done$/);
      await until('its stitches', async () => (await stitches(app)) > 3000, 20000);
      ok(Date.now() - began < 20000, 'within 20 seconds');
      equal((await design(app)).objects[0].shape.text, text, 'the text');
    },
  },
];

/** A text beside what is there already: with the text tool. */
async function addTextToDesign(app, text) {
  ok(await command(app, 'tool.text'), 'the text tool');
  const c = await app.box('.k-canvas');
  await app.tap(c.x + c.w * 0.5, c.y + c.h * 0.75);
  await until('the text box', () => app.typing());
  await app.settle();
  await app.type(text);
  await until('the text', async () => (await design(app)).objects.at(-1).shape.text === text || app.ev(`document.activeElement.value === ${JSON.stringify(text)}`));
  await app.press(/^Done$/);
  await until('the text in the design', async () => (await design(app)).objects.at(-1).shape.text === text);
}
