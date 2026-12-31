// The real Android app on a connected device or emulator: the page through the web view's DevTools (debug builds
// only), everything of the system (keyboard, pickers, share sheet, rotation) through adb.
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';
import { Page, sleep, until, patience } from './page.mjs';

const PKG = 'org.kasnak.app';
let gone = false;
const adb = (...a) => {
  if (gone) throw new Error('the device is gone');
  // a call that never ends would stop all tests after it
  try { return execFileSync('adb', a, { maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'pipe'], timeout: 180000, killSignal: 'SIGKILL' }); }
  catch (e) {
    if (e.code !== 'ETIMEDOUT') throw e;
    gone = true;
    throw new Error(`the device does not answer: adb ${a.join(' ').slice(0, 160)}`);
  }
};
const sh = (cmd) => adb('shell', cmd).toString();
const DOWNLOADS = '/sdcard/Download';

export async function openAndroid({ apk } = {}) {
  if (apk) adb('install', '-r', apk);
  await until('adb', () => { adb('root'); return true; }, 30000); // emulators only: a virtual hardware keyboard needs it; a new one may not answer yet
  adb('wait-for-device');
  // an emulator is born with a PC keyboard; a phone is not
  sh('for d in /sys/bus/serio/drivers/atkbd/serio*; do [ -e "$d" ] && basename $d > /sys/bus/serio/drivers/atkbd/unbind; done; true');
  sh('settings put system accelerometer_rotation 0');
  sh('settings put secure show_ime_with_hard_keyboard 0');
  patience.times = 2.5;
  const app = new AndroidApp();
  app.kind = 'android';
  const [w, h] = /(\d+)x(\d+)/.exec(sh('wm size').split('\n').filter((l) => l.includes('size')).pop()).slice(1).map(Number);
  const dpi = Number(/(\d+)\s*$/.exec(sh('wm density').trim())[1]);
  app.device = (Math.min(w, h) * 160) / dpi < 600 ? 'phone' : 'tablet';
  app.wide = w > h; // most tablets are at home sideways
  return app;
}

class AndroidApp extends Page {
  #last = 0;

  /**
   * To Android two taps within 0.3 s up to 100 px apart are a double tap, which selects words; so the finger takes its
   * time between two controls, except when `quick`. A page that scrolls takes the finger over and may not answer.
   */
  async touch(type, points, quick = false) {
    if (type === 'touchStart' && points.length === 1 && !quick) await sleep(this.#last + 350 - Date.now());
    if (type === 'touchEnd') this.#last = Date.now();
    await Promise.race([super.touch(type, points), sleep(4000)].map((p) => p.catch((e) => { if (!/timed out/.test(e.message)) throw e; })));
  }

  /** Down and up without waiting for the page between them: a slow one would turn the tap into a long one. */
  async tap(x, y) {
    await sleep(this.#last + 350 - Date.now());
    const down = this.touch('touchStart', [{ x, y }], true);
    await sleep(50);
    await Promise.all([down, this.touch('touchEnd', [])]);
    this.#last = Date.now();
    await sleep(200);
    await this.settle();
  }

  /** Places on the page as places on the screen, where the page begins under the system's bar. */
  #corners = {};
  async #onScreen(...xy) {
    const { ratio, held } = await this.ev('({ ratio: devicePixelRatio, held: screen.orientation.type })');
    if (!this.#corners[held]) {
      this.#corners[held] = await until('the web view', () => /class="android\.webkit\.WebView"[^>]*?bounds="\[(\d+),(\d+)\]/.exec(this.#screenful())?.slice(1).map(Number));
    }
    return xy.map((v, i) => Math.round(v * ratio + this.#corners[held][i % 2]));
  }
  /** Whatever may scroll with a finger of the system: one of DevTools can stop the web view from drawing, for good. The system's ends too early for a drawing, or for a bar that jumps to the finger. */
  async drag(x0, y0, x1, y1, how = {}) {
    if (await this.ev(`!!document.elementFromPoint(${x0}, ${y0})?.closest('.k-canvas, input[type=range], .k-sim-scrubber, .k-selbar, .k-tool-options')?.matches('.k-canvas, input, .k-sim-scrubber')`)) return super.drag(x0, y0, x1, y1, how);
    const { hold = 0, steps = 10 } = how;
    await sleep(this.#last + 350 - Date.now());
    const [a, b, c, d] = await this.#onScreen(x0, y0, x1, y1);
    const at = (i) => `${Math.round(a + ((c - a) * i) / steps)} ${Math.round(b + ((d - b) * i) / steps)}`;
    if (!hold || steps === 1) sh(`input swipe ${a} ${b} ${c} ${d} ${hold * 1000 || steps * 30 * patience.times}`);
    else sh([`input motionevent DOWN ${a} ${b}`, `sleep ${hold}`, ...Array.from({ length: steps }, (_, i) => `input motionevent MOVE ${at(i + 1)}`), `input motionevent UP ${c} ${d}`].join('; '));
    this.#last = Date.now();
    await sleep(300);
    await this.settle();
  }

  /** A fresh install, as `start` in browser.mjs. */
  async start({ language = 'en-GB', sideways = false, files = [] } = {}) {
    await this.keyboard(false);
    sh(`am force-stop ${PKG}; pm clear ${PKG}; rm -rf ${DOWNLOADS}/*`);
    for (const f of files) adb('push', f, `${DOWNLOADS}/`);
    sh('content call --uri content://media --method scan_volume --arg external_primary || true');
    sh(`cmd locale set-app-locales ${PKG} --locales ${language}`);
    this.rotation(sideways);
    await this.again();
    // now and then the system forgets the way it was turned
    for (let i = 0; i < 3 && (await this.ev('innerWidth > innerHeight')) !== sideways; i++) { this.rotation(sideways); await sleep(2000); }
    if ((await this.ev('innerWidth > innerHeight')) !== sideways) throw new Error('the device does not turn');
  }

  /** Start it (again): what the system closed comes back as a new process. */
  async again() {
    sh(`am force-stop ${PKG}`);
    this.errors.length = 0;
    sh(`am start -W -n ${PKG}/.MainActivity`);
    await this.attach();
  }

  async attach() {
    this.ws?.close();
    const url = await until('the page', async () => {
      const pid = sh(`pidof ${PKG} || true`).trim();
      if (!pid) return null;
      const port = adb('forward', 'tcp:0', `localabstract:webview_devtools_remote_${pid}`).toString().trim(); // a free one: two devices at once
      return (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((p) => p.type === 'page')?.webSocketDebuggerUrl;
    }, 60000);
    await this.connect(url);
    await this.send('Runtime.enable');
    await until('the app', () => this.ev(`!!document.querySelector('.kasnak-app:not([aria-busy])')`), 90000);
    await sleep(1500);
  }

  /** Leave the app for the home screen, and come back. */
  async home() { sh('input keyevent KEYCODE_HOME'); await sleep(1500); }
  async front() { sh(`am start -W -n ${PKG}/.MainActivity`); await sleep(1500); }
  /** The Back key of the system. True while Kasnak stays in front. */
  async back() { sh('input keyevent KEYCODE_BACK'); await sleep(1200); return sh('dumpsys activity activities | grep -m1 -i topResumedActivity').includes(PKG); }
  /** Another app hands over a file; `stopped` = Kasnak was not running. */
  async openFrom(file, { stopped = false } = {}) {
    sh(stopped ? `am force-stop ${PKG}` : 'input keyevent KEYCODE_HOME');
    adb('push', file, `${DOWNLOADS}/`);
    sh('content call --uri content://media --method scan_volume --arg external_primary || true');
    // the Files app of the device: a tap on the file, then on Kasnak where the system asks which app
    sh('am start -W -a android.intent.action.VIEW_DOWNLOADS');
    await sleep(1500);
    await this.pickFile(new RegExp(`^${basename(file).replace(/\./g, '\\.')}$`));
    for (const button of [/^(Open with )?Kasnak$/, /^Just once$/i]) {
      const q = this.nodes().find((v) => v.pkg !== PKG && button.test(v.text));
      if (q) { sh(`input tap ${q.x} ${q.y}`); await sleep(1500); }
    }
    await this.attach();
  }

  rotation(sideways) {
    this.sideways = sideways;
    sh(`cmd window user-rotation lock ${sideways === this.wide ? 0 : 1}`); // the setting alone loses to auto-rotate, which comes back
  }
  async rotate(sideways = !this.sideways) {
    this.rotation(sideways);
    await until('the page to turn', () => this.ev(`(innerWidth > innerHeight) === ${sideways} || !!document.activeElement?.matches('textarea,input')`));
    await sleep(1200);
  }

  /** The on-screen keyboard follows the focus; wait until it has come or gone. */
  async settle() {
    const typing = await this.typing().catch(() => false);
    if (typing !== !!this.keyboardOpen) {
      const open = typing && !this.hardware;
      // the system says so as soon as it is asked; the page moves when the keyboard is there
      await until('the keyboard', async () => this.softKeyboard() === open && (await this.ev(`'kKeyboard' in document.documentElement.dataset`)) === open, 6000).catch(() => {});
      this.keyboardOpen = typing;
      await sleep(500);
    }
  }
  softKeyboard() { return /mInputShown=true/.test(sh('dumpsys input_method | grep mInputShown')); }

  /** Connect or remove a real keyboard (a virtual USB one; emulators, or a rooted device). */
  async keyboard(on) {
    if (on === !!this.hardware) return;
    this.hardware = on;
    if (!on) {
      this.usb.kill();
      sh('pkill uinput || true');
    } else {
      const { spawn } = await import('node:child_process');
      this.usb = spawn('adb', ['shell', 'uinput', '-'], { stdio: ['pipe', 'ignore', 'inherit'] });
      const keys = Array.from({ length: 111 }, (_, i) => i + 1);
      this.usb.stdin.write(JSON.stringify({ id: 1, command: 'register', name: 'Test keyboard', vid: 0x18d1, pid: 0x5018, bus: 'usb', configuration: [{ type: 100, data: [1] }, { type: 101, data: keys }] }) + '\n');
    }
    await sleep(2500);
  }

  // ---- the design and its files

  design() { return this.ev(`(async () => { const invoke = window.__TAURI_INTERNALS__.invoke; const { active } = await invoke('document_list'); return invoke('design', { doc: active }); })()`); }

  /** The newest file with this ending that the user saved. */
  async savedFile(ending) {
    const name = sh(`ls -t ${DOWNLOADS} 2>/dev/null || true`).split('\n').map((s) => s.trim()).find((f) => f.toLowerCase().endsWith(ending));
    const size = () => name && Number(sh(`stat -c %s '${DOWNLOADS}/${name}'`));
    const now = size();
    if (!now) return null;
    await sleep(500);
    if (size() !== now) return null; // it is still being written
    const local = join(mkdtempSync(join(tmpdir(), 'kasnak-')), name);
    adb('pull', `${DOWNLOADS}/${name}`, local);
    return { name, bytes: readFileSync(local) };
  }

  // ---- windows of the system

  /** What the system says is on the screen; nothing while that moves, and never what was there before. */
  #screenful() { return sh('rm -f /sdcard/u.xml; uiautomator dump --windows /sdcard/u.xml > /dev/null 2>&1; cat /sdcard/u.xml 2> /dev/null || true'); }
  nodes() {
    return [...this.#screenful().matchAll(/<node [^>]*>/g)].map(([s]) => {
      const g = (k) => new RegExp(` ${k}="([^"]*)"`).exec(s)?.[1] ?? '';
      const [a, b, c, d] = g('bounds').match(/\d+/g)?.map(Number) ?? [0, 0, 0, 0];
      return { text: g('text') || g('content-desc'), pkg: g('package'), type: g('class'), x: (a + c) / 2, y: (b + d) / 2, h: d - b };
    });
  }
  async system(re) {
    const q = await until(`system button ${re}`, () => this.nodes().find((v) => v.pkg !== PKG && re.test(v.text)), 25000);
    sh(`input tap ${q.x} ${q.y}`);
    await sleep(1200);
  }
  /** Width and height as the device is held now. */
  #screen() {
    const [a, b] = /(\d+)x(\d+)/.exec(sh('wm size').split('\n').filter((l) => l.includes('size')).pop()).slice(1).map(Number).sort((p, q) => p - q);
    return this.sideways ? [b, a] : [a, b];
  }
  /** Taps something in a list of the system, which may have to scroll to it. */
  async #inList(what, match) {
    let way = 1, seen;
    for (let i = 0; i < 16; i++) {
      const q = await until(what, () => this.nodes().find(match), 5000).catch(() => null);
      if (q) { sh(`input tap ${q.x} ${q.y}`); return sleep(1200); }
      // inside the list: a tablet closes a small one after a touch beside it
      const nodes = this.nodes(), now = nodes.map((v) => v.text).join();
      if (now === seen) way = -way; // at the end: it may be above
      seen = now;
      const list = nodes.filter((v) => /ListView|RecyclerView|GridView/.test(v.type)).sort((p, q) => q.h - p.h)[0];
      const [w, h] = this.#screen();
      const { x, y, h: high } = list ?? { x: w / 2, y: h / 2, h };
      sh(`input swipe ${x} ${y + way * high * 0.2} ${x} ${y - way * high * 0.2} 500`);
      await sleep(600);
    }
    throw new Error(`${what} is not there (${seen})`);
  }
  pickEntry(sel, entry) { return this.#inList(`"${entry}"`, (v) => v.text.trim() === entry.trim()); } // an entry in a group is moved in with spaces
  /** The system's file picker, which starts in Downloads or Recent. */
  async pickFile(re) { await this.#inList(`the file ${re}`, (v) => v.pkg !== PKG && re.test(v.text)); await sleep(500); }

  /** Cuts every network of the device, or gives them back. */
  async offline(on) {
    sh(`cmd connectivity airplane-mode ${on ? 'enable' : 'disable'}`);
    await until('the network', () => sh('settings get global airplane_mode_on').trim() === (on ? '1' : '0'));
    await sleep(2000);
  }
  /** The system's save window: take its folder and name. */
  async confirmSave() { await this.system(/^save$/i); }

  async shot(file) { writeFileSync(file, adb('exec-out', 'screencap', '-p')); }
  async close() {
    await this.keyboard(false);
    this.ws?.close();
  }
}
