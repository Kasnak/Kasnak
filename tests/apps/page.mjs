// The page of the app, whatever it runs in: find things the way a person does (by their visible name, and only
// when a finger can reach them) and use them by touch.
import { writeFileSync } from 'node:fs';

export const sleep = (ms) => new Promise((r) => setTimeout(r, Math.max(0, ms)));

/** An emulator without a graphics card needs longer for everything. */
export const patience = { times: 1 };
export async function until(what, f, ms = 15000) {
  const end = Date.now() + ms * patience.times;
  let last = '';
  for (;;) {
    let v = null;
    try { v = await f(); } catch (e) { last = ` (${e.message})`; }
    if (v) return v;
    if (Date.now() > end) throw new Error(`waited for ${what}${last}`);
    await sleep(150);
  }
}

const CONTROLS = 'button,a,label,input,textarea,select,[role=button],[role=menuitem],[role=menuitemcheckbox],[role=menuitemradio],[role=tab],[role=option],[role=radio],[role=switch],[role=slider]';

/**
 * Runs in the page: where an element is on the screen. An older web view leaves the Interface size out of what it
 * says about an element (Chrome before 128: `zoom` of the element and everything around it).
 */
const RECT = `(el) => {
  const r = el.getBoundingClientRect(), size = Number(document.documentElement.style.getPropertyValue('--k-ui-scale')) || 1;
  if (size === 1) return r;
  window.kZoomLeftOut ??= (() => {
    const d = document.createElement('div');
    d.style.cssText = 'position:fixed;zoom:2;width:10px';
    document.body.append(d);
    const { width } = d.getBoundingClientRect();
    d.remove();
    return width < 15;
  })();
  if (!window.kZoomLeftOut) return r;
  let z = 1;
  // only this one: the web view of a phone may count the density of its screen as a zoom too
  for (let e = el; e; e = e.parentElement) if (Math.abs(getComputedStyle(e).zoom - size) < 0.001) z *= size;
  return new DOMRect(r.x * z, r.y * z, r.width * z, r.height * z);
}`;

/** Runs in the page: the matching elements, what covers each one, and where a finger would press it. */
const LOOK = `(re, sel, scroll) => {
  const out = [], rect = ${RECT};
  // what a keyboard covers (iOS) cannot be pressed
  const top = visualViewport.offsetTop, bottom = Math.min(innerHeight, top + visualViewport.height);
  for (const el of document.querySelectorAll(sel)) {
    // both spellings: Android's web view may be older than the names of today
    if (!el.checkVisibility({ visibilityProperty: true, opacityProperty: true, checkVisibilityCSS: true, checkOpacity: true })) continue;
    const name = (el.getAttribute('aria-label') || el.innerText || el.value || el.title || '').trim().replace(/\\s+/g, ' ');
    if (!re.test(name)) continue;
    if (scroll) el.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    const middle = () => { const b = rect(el); return document.elementFromPoint(b.x + b.width / 2, b.y + b.height / 2); };
    if (scroll && !el.contains(middle())) el.scrollIntoView({ block: 'center', inline: 'nearest' });
    const r = rect(el);
    const x = Math.max(r.left, 0) + (Math.min(r.right, innerWidth) - Math.max(r.left, 0)) / 2;
    const y = Math.max(r.top, top) + (Math.min(r.bottom, bottom) - Math.max(r.top, top)) / 2;
    const on = r.width > 0 && r.height > 0 && r.right > 0 && r.bottom > top && r.left < innerWidth && r.top < bottom;
    const hit = on ? document.elementFromPoint(x, y) : null;
    const ok = !!hit && (el === hit || el.contains(hit) || (hit.closest('label') && hit.closest('label').contains(el)));
    out.push({ name, x, y, w: r.width, h: r.height, ok, disabled: !!el.disabled || el.getAttribute('aria-disabled') === 'true',
      why: ok ? '' : on ? 'covered by ' + (hit ? hit.tagName.toLowerCase() + '.' + String(hit.className.baseVal ?? hit.className).split(' ').join('.') : 'nothing') : 'outside the screen' });
  }
  return out;
}`;

export class Page {
  #id = 0;
  #waiting = new Map();
  errors = [];

  async connect(url) {
    this.ws = new WebSocket(url);
    await new Promise((r, j) => { this.ws.onopen = r; this.ws.onerror = () => j(new Error('no connection to the page')); });
    this.ws.onmessage = (m) => {
      const d = JSON.parse(m.data);
      if (d.method === 'Runtime.exceptionThrown') this.errors.push(d.params.exceptionDetails.exception?.description ?? d.params.exceptionDetails.text);
      // a browser asks before it leaves unsaved work; the apps have no such question
      if (d.method === 'Page.javascriptDialogOpening') this.send('Page.handleJavaScriptDialog', { accept: true }).catch(() => {});
      this.#waiting.get(d.id)?.(d);
      this.#waiting.delete(d.id);
    };
  }

  send(method, params = {}) {
    return new Promise((resolve, reject) => {
      if (this.ws.readyState !== WebSocket.OPEN) throw new Error('the page is gone');
      const id = ++this.#id;
      const t = setTimeout(() => { this.#waiting.delete(id); reject(new Error(`${method} timed out`)); }, 30000);
      this.#waiting.set(id, (d) => { clearTimeout(t); d.error ? reject(new Error(d.error.message)) : resolve(d.result); });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  async ev(expression) {
    const r = await this.send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description?.split('\n')[0] ?? 'error in the page');
    return r.result.value;
  }

  // ---- fingers

  touch(type, points) { return this.send('Input.dispatchTouchEvent', { type, touchPoints: points }); }
  async settle() {}
  /** Does the element with the focus take text? */
  typing() { return this.ev(`!!document.activeElement?.matches('textarea:not([readonly]), input:not([type=button], [type=checkbox], [type=radio], [type=range], [type=color], [type=file], [readonly])')`); }
  async tap(x, y) {
    await this.touch('touchStart', [{ x, y }]);
    await sleep(50);
    await this.touch('touchEnd', []);
    await sleep(200);
    await this.settle();
  }
  /** Taps one right after the other, faster than `tap`: a person who places points. */
  async taps(places) {
    for (const [x, y] of places) {
      await this.touch('touchStart', [{ x, y }], true);
      await sleep(40);
      await this.touch('touchEnd', []);
      await sleep(80);
    }
    await sleep(200);
  }
  /** `hold` = seconds the finger rests before it moves. */
  async drag(x0, y0, x1, y1, { hold = 0, steps = 10 } = {}) {
    await this.touch('touchStart', [{ x: x0, y: y0 }]);
    await sleep(hold * 1000);
    for (let i = 1; i <= steps; i++) { await this.touch('touchMove', [{ x: x0 + ((x1 - x0) * i) / steps, y: y0 + ((y1 - y0) * i) / steps }]); await sleep(20); }
    await this.touch('touchEnd', []);
    await sleep(300);
    await this.settle();
  }
  async pinch(x, y, from, to, steps = 10) {
    const at = (d) => [{ x: x - d, y, id: 0 }, { x: x + d, y, id: 1 }];
    await this.touch('touchStart', [at(from)[0]]);
    await this.touch('touchStart', at(from));
    for (let i = 1; i <= steps; i++) { await this.touch('touchMove', at(from + ((to - from) * i) / steps)); await sleep(20); }
    await this.touch('touchEnd', []);
    await sleep(300);
  }

  // ---- finding and pressing what is on the screen

  look(re, sel = CONTROLS, scroll = false) { return this.ev(`(${LOOK})(${re}, ${JSON.stringify(sel)}, ${scroll})`); }
  /** The first control with this name that a finger can press; the last one drawn wins (menus and windows). */
  async reach(re, sel) {
    let seen = [];
    let last = null;
    return until(`${re}`, async () => {
      seen = await this.look(re, sel, true);
      const hit = (await this.look(re, sel)).reverse().find((e) => e.ok && !e.disabled);
      if (!hit && seen.length) throw new Error(`${re} is there but ${seen.map((e) => e.why || (e.disabled ? 'switched off' : 'reachable')).join(', ')}`);
      // nobody hits what still moves
      const still = hit && last && hit.x === last.x && hit.y === last.y;
      last = hit;
      return still && hit;
    }, 8000);
  }
  async press(re, sel) { const e = await this.reach(re, sel); await this.tap(e.x, e.y); return e; }
  /** Pick from a drop-down list: `re` = the entry's words. */
  async choose(sel, re) {
    const e = await this.reach(/./, sel);
    const entry = await this.ev(`[...document.querySelector(${JSON.stringify(sel)}).options].find((o) => ${re}.test(o.text))?.text ?? null`);
    if (!entry) throw new Error(`no entry ${re} in ${sel}`);
    await this.tap(e.x, e.y);
    await this.pickEntry(sel, entry);
    await until(`"${entry}" to be chosen`, () => this.ev(`document.querySelector(${JSON.stringify(sel)}).selectedOptions[0].text === ${JSON.stringify(entry)}`));
    await sleep(300);
  }
  async has(re, sel) { return (await this.look(re, sel)).some((e) => e.ok); }
  /** Text into the field that has the focus, the way an on-screen keyboard gives it. */
  async type(text) { await this.send('Input.insertText', { text }); await sleep(400); }
  /** All of the field's text, and still so a moment later: on a slow phone a tap can turn into a long one, which chooses a word. */
  selectAll() {
    return until('all of the field to be selected', async () => {
      await this.ev('document.activeElement.select()');
      await sleep(250);
      return this.ev('((e) => !e.selectionEnd || (e.selectionStart === 0 && e.selectionEnd === e.value.length))(document.activeElement)');
    });
  }
  /** Writes over all that the field holds. A slow phone may select a word after all, so look and write again. */
  async write(text) {
    for (let i = 0; i < 3; i++) {
      await this.selectAll();
      await this.type(String(text));
      if ((await this.ev('document.activeElement.value')) === String(text)) return;
    }
    throw new Error(`the field does not take "${text}": ${await this.ev('document.activeElement.value')}`);
  }
  async key(key, { ctrl = false, shift = false } = {}) {
    if (key === 'a' && ctrl && (await this.typing())) return this.selectAll();
    const code = { Enter: 13, Escape: 27, Delete: 46, Backspace: 8, Tab: 9 }[key] ?? key.toUpperCase().charCodeAt(0);
    const p = { key, code: key.length === 1 ? `Key${key.toUpperCase()}` : key, windowsVirtualKeyCode: code, modifiers: (ctrl ? 2 : 0) | (shift ? 8 : 0), ...(key === 'Enter' && !ctrl ? { text: '\r' } : {}) };
    await this.send('Input.dispatchKeyEvent', { type: 'keyDown', ...p });
    await this.send('Input.dispatchKeyEvent', { type: 'keyUp', ...p });
    await sleep(250);
    await this.settle();
  }
  box(sel) { return this.ev(`(() => { const e = document.querySelector(${JSON.stringify(sel)}), r = e && (${RECT})(e); return r && { x: r.x, y: r.y, w: r.width, h: r.height }; })()`); }
  text(sel) { return this.ev(`document.querySelector(${JSON.stringify(sel)})?.innerText ?? ''`); }
  async shot(file) {
    const { data } = await this.send('Page.captureScreenshot', { format: 'png' });
    writeFileSync(file, Buffer.from(data, 'base64'));
  }
}

// ---- judging

export function ok(value, what) { if (!value) throw new Error(`not so: ${what}`); }
export function equal(value, expected, what) {
  const [a, b] = [JSON.stringify(value), JSON.stringify(expected)];
  if (a === b) return;
  let i = 0; // long lists differ somewhere in the middle: show that place
  while (a?.length > 300 && a[i] === b?.[i]) i++;
  i = Math.max(0, i - 60);
  throw new Error(`${what}: ${i ? '…' : ''}${a?.slice(i, i + 300)} instead of ${i ? '…' : ''}${b?.slice(i, i + 300)}`);
}
