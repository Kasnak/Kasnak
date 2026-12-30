import { until, sleep } from '../page.mjs';
import { command, draw, emptySpot, intoEditor } from '../steps.mjs';
const F = '.k-properties input[inputmode=decimal], .k-properties [role=spinbutton]';
export default [{ name: 'probe: a tap beside a field', async run(app) {
  await intoEditor(app); await draw(app); await sleep(1500);
  await app.ev(`(() => { window.__l = []; for (const k of ['pointerdown', 'pointerup', 'pointercancel', 'contextmenu', 'focusout', 'resize']) addEventListener(k, (e) => __l.push([k, Math.round(e.timeStamp), Math.round(performance.now()), e.pointerType || '', (e.target.closest ? (e.target.className.baseVal ?? e.target.className ?? '') : 'window').toString().slice(0, 30)].join(' ')), true);
    new MutationObserver(() => { const m = !!document.querySelector('.k-menu'); if (m !== window.__m) { window.__m = m; __l.push('MENU ' + m + ' ' + Math.round(performance.now())); } }).observe(document.body, { childList: true, subtree: true });
    let t = performance.now(); setInterval(() => { const n = performance.now(); if (n - t > 400) __l.push('PAUSE ' + Math.round(t) + '..' + Math.round(n)); t = n; }, 50); })()`);
  const all = await app.look(/./, F); console.log('  LOG fields', all.map((f) => f.name + (f.ok ? '' : '-')).join(', ').slice(0, 200));
  let bad = 0;
  for (let i = 0; i < 40; i++) {
    await app.ev('__l.length = 0');
    const f = (await app.look(/./, F)).filter((q) => q.ok && !q.disabled)[0];
    await app.tap(f.x, f.y); await until('typing', () => app.typing(), 6000).catch(() => {});
    await app.settle(); await app.write(String(20 + (i % 9)));
    await app.tap(...(await emptySpot(app, '.k-canvas'))); await sleep(1500);
    const menu = await app.has(/^(Paste|Cut)/, '.k-menu-item');
    if (menu || i < 2) console.log(`  LOG ${i} ${menu ? 'MENU' : 'fine'}\n  LOG    ` + (await app.ev('__l')).join('\n  LOG    '));
    if (menu) { bad++; if (bad < 3) await app.shot(`${app.shots}-menu-${i}.png`); await app.key('Escape'); await sleep(600); }
  }
  console.log('  LOG menus', bad, 'of 40');
} }];
