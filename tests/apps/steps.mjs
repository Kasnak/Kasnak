// Steps many scenarios share, each done the way a person does it.
import { readFileSync } from 'node:fs';
import { parse } from 'node:path';
import { equal, ok, sleep, until } from './page.mjs';

/** From the first screen to the empty hoop. */
export async function intoEditor(app) {
  await until('the first screen', () => app.has(/^Skip$/, '.k-modal-footer button'), 30000);
  await app.press(/^Skip$/, '.k-modal-footer button');
  await app.press(/^Not now$/);
  await sleep(300);
}

/** How the file windows of the systems name a file: Android in full, iOS "flower, svg, 03:00" for the kinds it knows. */
export function fileNamed(path) {
  const { name, ext } = parse(path), plain = (s) => s.replace(/[.()+]/g, '\\$&');
  return new RegExp(`^${plain(name)}(${plain(ext)}|, ${plain(ext.slice(1))}|$)`);
}

/** Add text on the empty hoop and type; the text box keeps the focus. */
export async function addText(app, text) {
  await app.press(/^Add text/);
  await until('the text box', () => app.typing());
  await app.settle();
  await app.type(text);
  await until('the new text', () => app.ev(`document.activeElement.value === ${JSON.stringify(text)}`));
}

export const design = (app) => app.design();
/** Stitches as the status bar tells them. */
export const stitches = async (app) => Number((await app.ev(`document.querySelector('.s-stitches')?.textContent ?? ''`)).replace(/\/.*/, '').replace(/\D/g, ''));

export function onlyText(design, text) {
  equal(design.objects.length, 1, 'number of objects');
  equal(design.objects[0].shape.text, text, 'the text');
}

/** A free place inside `sel`, a finger's width away from every control. */
export async function emptySpot(app, sel) {
  const spot = await app.ev(`(() => {
    const box = document.querySelector(${JSON.stringify(sel)});
    const r = box.getBoundingClientRect();
    // the system keeps taps on the very edge of the screen
    const top = Math.max(r.top, visualViewport.offsetTop, 16), bottom = Math.min(r.bottom, visualViewport.offsetTop + visualViewport.height);
    const free = (x, y) => {
      const e = document.elementFromPoint(x, y);
      return e && box.contains(e) && !e.closest('button, input, label, textarea, select, a, [role=button], [role=radio], .k-selbar, .k-tool-options');
    };
    for (const far of [24, 16, 12]) // nearer than that Android gives the tap to the control beside it
      for (let y = top + 8; y < bottom - 8; y += 6)
        for (let x = Math.max(r.left, 0) + far + 2; x < Math.min(r.right, innerWidth) - far - 2; x += 10)
          if ([-far, 0, far].every((dx) => [-far, 0, far].every((dy) => free(x + dx, Math.min(bottom - 2, Math.max(top + 2, y + dy)))))) return [x, y];
    return null;
  })()`);
  if (!spot) throw new Error(`no free place in ${sel}`);
  return spot;
}

/** English names of the commands, from COVERAGE.md. */
const NAMES = new Map([...readFileSync(new URL('./COVERAGE.md', import.meta.url), 'utf8').matchAll(/^\| `command ([^`]+)` \| (.*?) \|/gm)].map((m) => [m[1], m[2]]));

/** Run any command by finger: menu, Help, "Command palette", type its name, tap it. False when it is switched off now. */
export async function command(app, id) {
  if (!NAMES.has(id)) throw new Error(`no command ${id} in COVERAGE.md`);
  await app.press(/^(Main )?menu$/i);
  await app.press(/^Help/, '[role=menuitem]');
  await app.press(/^Command palette/, '[role=menuitem]');
  await app.press(/./, '.k-palette-search input');
  await app.type(NAMES.get(id).replace(/…$/, '').replace('click', 'tap')); // the list has the names computers show
  const item = `[id="k-cmd-${id}"]`;
  if (!(await app.ev(`!!document.querySelector('${item}')`))) {
    await app.key('Escape');
    return false;
  }
  await app.press(/./, `${item} .k-menu-label`);
  await sleep(400);
  return true;
}

/** Draw a shape by finger; `at` = corners as parts of the canvas. Returns the new object. */
export async function draw(app, tool = 'tool.rect', at = [0.3, 0.3, 0.6, 0.5]) {
  const before = (await design(app)).objects.length;
  ok(await command(app, tool), `${tool} is available`);
  const c = await app.box('.k-canvas');
  await app.drag(c.x + c.w * at[0], c.y + c.h * at[1], c.x + c.w * at[2], c.y + c.h * at[3]);
  return until(`the shape of ${tool}`, async () => { const { objects } = await design(app); return objects.length > before && objects.at(-1); });
}

/** What Undo takes back must come back with Redo. Leaves the design as it is now. */
export async function undoable(app, before) {
  const after = JSON.stringify((await design(app)).objects);
  await app.press(/^Undo/);
  await until('Undo', async () => JSON.stringify((await design(app)).objects) === JSON.stringify(before.objects));
  await app.press(/^Redo/);
  await until('Redo', async () => JSON.stringify((await design(app)).objects) === after);
}
