// Every language of the interface on the main screens: chosen by finger, read in the right direction, nothing cut
// off, nothing out of reach. Names differ per language, so controls are found by their place here.
import { equal, ok, sleep, until } from '../page.mjs';
import { design } from '../steps.mjs';

const LANGUAGES = {
  en: 'English', tr: 'Türkçe', de: 'Deutsch', es: 'Español', fr: 'Français', 'zh-Hans': '中文（简体）', 'zh-Hant': '中文（繁體）', ja: '日本語', ko: '한국어',
  ru: 'Русский', uk: 'Українська', el: 'Ελληνικά', vi: 'Tiếng Việt', ar: 'العربية', he: 'עברית', hi: 'हिन्दी', th: 'ไทย',
};
const RTL = ['ar', 'he'];

const IN_WINDOW = ['button', 'select', 'input:not([type=radio], [type=checkbox])'].map((t) => `[role=dialog] ${t}`).join() + ',[role=menu] [role=menuitem]';

/** Words that are cut off or stick out of the screen, where nothing scrolls to them. */
const CUT = `(() => {
  const out = [];
  const seen = (e) => e.checkVisibility({ visibilityProperty: true, opacityProperty: true });
  for (const e of document.querySelectorAll('.kasnak-app *, [role=dialog] *, [role=menu] *')) {
    if (![...e.childNodes].some((n) => n.nodeType === 3 && n.data.trim()) || !seen(e) || e.closest('svg, canvas, textarea, option, .k-ruler')) continue;
    const r = e.getBoundingClientRect(), s = getComputedStyle(e);
    if (r.width < 2 || r.height < 2) continue;
    let scrolls = false, clip = null;
    for (let p = e; p && p !== document.body; p = p.parentElement) {
      const o = getComputedStyle(p).overflowX;
      if (p !== e && (o === 'auto' || o === 'scroll')) { scrolls = true; break; }
      if (o === 'hidden' || o === 'clip') { const b = p.getBoundingClientRect(); clip ??= b; }
    }
    if (scrolls) continue;
    const words = e.innerText.trim().slice(0, 40);
    if (s.textOverflow !== 'ellipsis' && e.scrollWidth > e.clientWidth + 2 && s.overflowX !== 'visible' && s.display !== 'inline') out.push('cut: ' + words);
    else if (r.right > innerWidth + 2 || r.left < -2) out.push('outside: ' + words);
    else if (clip && s.textOverflow !== 'ellipsis' && (r.right > clip.right + 2 || r.left < clip.left - 2)) out.push('clipped: ' + words);
  }
  return [...new Set(out)];
})()`;

const scenario = ([code, name]) => ({
  name: `Language ${code}: chosen by finger, whole and within reach`,
  async run(app) {
    await until('the first screen', () => app.has(/./, '.k-modal-footer button'), 30000);
    if (code !== 'en') {
      const list = '[role=dialog] select';
      const entry = await app.ev(`[...document.querySelector('${list}').options].find((o) => o.text.startsWith(${JSON.stringify(name)})).text`);
      await app.press(/./, list);
      await app.pickEntry(list, entry);
    }
    await until(name, () => app.ev(`document.documentElement.lang === ${JSON.stringify(code)}`));
    const faults = [];
    const check = async (where) => {
      await sleep(400);
      for (const t of await app.ev(CUT)) faults.push(`${where}: ${t}`);
    };
    /** In a window every control must be within reach of a finger. */
    const inWindow = async (where) => {
      await check(where);
      for (const e of await app.look(/./, IN_WINDOW, true)) if (!e.ok && !e.disabled) faults.push(`${where}: "${e.name}" ${e.why}`);
    };

    equal(await app.ev(`getComputedStyle(document.querySelector('.kasnak-app')).direction`), RTL.includes(code) ? 'rtl' : 'ltr', 'reading direction');
    await inWindow('first screen');
    await app.press(/./, '.k-modal-footer button:not(.primary)');
    await check('lessons');
    await app.press(/./, '.k-lesson footer button');
    await check('start');
    await app.press(/./, '[data-lesson="empty-text"]');
    await until('the text box', () => app.typing());
    await app.settle();
    await app.type('Ada');
    await app.press(/./, '.k-lt-text-label .k-btn.primary'); // Done
    await until('the text', async () => (await design(app)).objects[0]?.shape.text === 'Ada');
    await check('text');

    await app.press(/./, '.k-hamburger, .k-menu-btn');
    await until('the menu', () => app.has(/./, '[role=menuitem]'));
    await inWindow('menu');
    if (code !== 'en') ok(!(await app.has(/^(File|Edit|View|Help)$/, '[role=menuitem]')), 'the menu is not in English');
    const m = await app.box('[role=menu]'); // a tap beside the menu closes it
    const right = (await app.ev('innerWidth')) - m.x - m.w;
    await app.tap(right > m.x ? m.x + m.w + 30 : m.x - 30, m.y + 100);
    await until('the menu to close', () => app.ev(`!document.querySelector('[role=menu]')`));
    await app.press(/./, '.k-topbar .k-export-btn, .k-topbar button.primary');
    await inWindow('export window');
    await app.shot(`${app.shots}.png`);
    await app.press(/./, '[role=dialog] .k-modal-close');
    equal(faults, [], 'faults');
  },
});

export default Object.entries(LANGUAGES).map(scenario);
