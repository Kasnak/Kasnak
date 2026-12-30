// Every lesson from start to end by finger, doing only what its text says: each step's control must be on the screen,
// uncovered, and the step must move on by itself.
import { drawPicture } from '../pictures.mjs';
import { equal, ok, sleep, until } from '../page.mjs';
import { emptySpot } from '../steps.mjs';

const heading = (app) => app.text('.k-lesson h3');

async function begin(app, title) {
  await until('the first screen', () => app.has(/^Skip$/, '.k-modal-footer button'), 30000);
  await app.press(/^Skip$/, '.k-modal-footer button');
  await app.press(new RegExp(`^Start: ${title}`));
  await sleep(500);
}

/** One step: `act` gets the highlighted control (`points`: does the step highlight one?). */
async function step(app, title, act, points = true) {
  await until(`the step "${title}" (now: ${await heading(app)})`, async () => (await heading(app)) === title);
  // a simulator reports the Mac's keyboard until the on-screen one has opened, so its sentence is there on iOS
  const said = (await app.text('.k-lesson-text')).replace(app.kind === 'ios' ? / Or press .*/ : /^$/, '');
  ok(!/click|ctrl|hover|point at|press delete/i.test(said), `the text of "${title}" is for a finger: ${said}`);
  let last = null;
  const target = points && await until(`"${title}": the highlighted control, free for a finger`, async () => {
    if (await app.ev(`!!document.querySelector('.k-lesson-lost')`)) throw new Error('it is not on the screen');
    const [t] = await app.look(/^/, '[data-lesson-target]');
    if (t && !t.ok) throw new Error(t.why);
    const still = t && last && t.x === last.x && t.y === last.y;
    last = t;
    return still && t;
  });
  await act(target);
  await until(`"${title}" to be done`, async () => (await heading(app)) !== title, 12000);
}
const tap = (app) => (t) => app.tap(t.x, t.y);
const end = async (app, lesson) => {
  equal(await heading(app), 'Well done!', `the end of "${lesson}"`);
  await app.reach(/^Next|^All lessons/, '.k-lesson button');
};

async function exportIt(app) {
  await app.press(/^Export as /, '[role=dialog] .k-modal-footer button');
  await app.confirmSave();
  const file = await until('the machine file', () => app.savedFile('.vp3'), 20000);
  ok(file.bytes.length > 500 && file.bytes.toString('latin1', 0, 5) === '%vsm%', `a VP3 file (${file.bytes.length} bytes)`);
}

export default [
  {
    name: 'Lesson: Your first design',
    async run(app) {
      await begin(app, 'Your first design');
      await step(app, 'Add some text', tap(app));
      await step(app, 'Write your own words', async (t) => {
        if (!(await app.typing())) await app.tap(t.x, t.y);
        await app.settle();
        await app.type('Ada');
        await app.press(/^Done$/);
      });
      await step(app, 'Choose a font', async (t) => {
        await app.tap(t.x, t.y);
        await app.press(/^Kasnak (Brush|Script)/, '.k-lt-font-popover [role=option]');
      });
      await step(app, 'Set the size', async (t) => {
        await app.tap(t.x, t.y);
        await app.settle();
        await app.write(25);
        await app.tap(...(await emptySpot(app, '.k-lesson'))); // the number keys of an iPhone have no Enter
      });
      await step(app, 'Watch it sew', tap(app));
      await step(app, 'Save it for your machine', async (t) => { await app.tap(t.x, t.y); await exportIt(app); });
      await end(app, 'Your first design');
      const [text] = (await app.design()).objects;
      equal([text.shape.text, text.shape.height_mm], ['Ada', 25], 'text and letter height');
    },
  },
  {
    name: 'Lesson: Shapes and fills', // shapes
    async run(app) {
      await begin(app, 'Shapes and fills');
      await step(app, 'Pick a shape', async (t) => { await app.tap(t.x, t.y); if (!/^Ellipse/.test(t.name)) await app.press(/^Ellipse/); });
      await step(app, 'Draw it', async () => {
        const c = await app.box('.k-canvas');
        await app.drag(c.x + c.w * 0.3, c.y + c.h * 0.3, c.x + c.w * 0.65, c.y + c.h * 0.6);
      }, false);
      await step(app, 'Try satin', () => app.press(/^Satin/, '[data-lesson-target] *'));
      await step(app, 'Back to fill', () => app.press(/^Fill/, '[data-lesson-target] *'));
      await step(app, 'Turn the stitches', () => app.press(/^90°/));
      await step(app, 'Pick a colour', () => app.press(/./, '[data-lesson-target] [role=radio]:nth-child(3)'));
      await step(app, 'Add a satin border', tap(app));
      await end(app, 'Shapes and fills');
      equal((await app.design()).objects.map((o) => o.stitch.type), ['fill', 'satin'], 'a fill and its border');
    },
  },
  {
    name: 'Lesson: From a picture',
    on: ['android', 'ios'], // the web engine has no picture tool
    start: { files: [drawPicture('leaf.png')] },
    async run(app) {
      await begin(app, 'From a picture');
      await step(app, 'Open Image to embroidery', tap(app));
      await step(app, 'Choose a picture', async (t) => { await app.tap(t.x, t.y); await app.pickFile(/^leaf/); });
      await step(app, 'Make it embroidery', tap(app));
      const pieces = (await app.design()).objects.length;
      ok(pieces >= 2, `the picture became ${pieces} pieces`);
      await step(app, 'Clean it up', async () => {
        await app.press(/./, '.k-seq-card:last-of-type');
        await app.press(/^Delete$/);
      });
      equal((await app.design()).objects.length, pieces - 1, 'one piece less');
      await step(app, 'Watch it sew', tap(app));
      await end(app, 'From a picture');
    },
  },
  {
    name: 'Lesson: Getting it on fabric',
    async run(app) {
      await begin(app, 'Getting it on fabric');
      await step(app, 'Start with a design', async (t) => { await app.tap(t.x, t.y); await app.press(/^Star patch/); });
      await step(app, 'Machine and hoop', async (t) => {
        if (/^\d|hoop/i.test(t.name) && t.w < 200) { await app.tap(t.x, t.y); await sleep(500); await app.tap(t.x, t.y); return; }
        await app.choose('[data-group="design.machine"] .k-group-body select', /^240 × 150/);
      });
      await step(app, 'Fabric', async (t) => {
        if (!(await app.ev(`!!document.querySelector('[data-group="design.fabric"] .k-group-body')`))) await app.press(/^Fabric/, '.k-group-toggle');
        await app.choose('[data-group="design.fabric"] .k-group-body select', /^Denim/);
      });
      await step(app, 'Sewing order', async () => {
        const at = await app.look(/./, '.k-seq-card');
        await app.drag(at[2].x, at[2].y, at[0].x - at[0].w / 2 + 4, at[0].y, { hold: 0.6 });
      });
      equal((await app.design()).objects.map((o) => o.name), ['Patch edge', 'Patch', 'Star'], 'the new order');
      await step(app, 'The final look', tap(app));
      await app.press(/^Close$/, '[role=dialog] button');
      await step(app, 'Save the machine file', async (t) => { await app.tap(t.x, t.y); await exportIt(app); });
      await end(app, 'Getting it on fabric');
    },
  },
];
