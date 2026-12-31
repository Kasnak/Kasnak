// The real iPhone and iPad app in a simulator (Mac with Xcode and xcodegen): the page through Safari's web
// inspector, fingers and the system's own windows through a UI test that waits for orders (ios/Tests/Fingers.swift).
import { execFileSync, spawn } from 'node:child_process';
import { createWriteStream, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { homedir } from 'node:os';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { Inspector } from './inspector.mjs';
import { Page, sleep, until } from './page.mjs';

const BUNDLE = 'org.kasnak.app';
const here = dirname(fileURLToPath(import.meta.url));
const simctl = (...a) => execFileSync('xcrun', ['simctl', ...a], { stdio: ['ignore', 'pipe', 'pipe'], maxBuffer: 1 << 26 }).toString().trim();

/** `id` = the simulator, `apk` = the built Kasnak.app (debug, arm64-sim). */
export async function openIos(id, { apk } = {}) {
  if (!apk || !existsSync(apk)) throw new Error('Give the built app: --app=…/Kasnak.app');
  const app = new IosApp();
  Object.assign(app, { kind: 'ios', id, bundle: apk, device: /iPad/.test(simctl('list', 'devices').split('\n').find((l) => l.includes(id))) ? 'tablet' : 'phone' });
  await app.boot();
  return app;
}

class IosApp extends Page {
  #orders = [];
  #hand = null;
  #answer = null;

  async boot() {
    if (!simctl('list', 'devices', 'booted').includes(this.id)) simctl('boot', this.id);
    simctl('bootstatus', this.id);
    // a simulator has a real keyboard and folds the one on the screen away; this brings it back
    simctl('spawn', this.id, 'defaults', 'write', 'com.apple.keyboard.preferences', 'AutomaticMinimizationEnabled', '-bool', 'false');
    await this.fingers();
  }

  /** Starts the UI test and its order window. */
  async fingers() {
    this.#hand = this.#answer = null;
    this.#orders = [];
    this.server = createServer((req, res) => {
      let body = '';
      req.on('data', (d) => (body += d));
      req.on('end', () => {
        this.#answer?.(body ? JSON.parse(body) : {});
        this.#answer = null;
        this.#hand = res;
        this.#next();
      });
    });
    await new Promise((r) => this.server.listen(0, '127.0.0.1', r));
    const project = join(here, 'ios');
    // once: an iPhone and an iPad may run side by side
    const age = (file) => statSync(join(project, file), { throwIfNoEntry: false })?.mtimeMs ?? 0;
    if (age('Fingers.xcodeproj/project.pbxproj') < age('project.yml')) execFileSync('xcodegen', ['generate'], { cwd: project, stdio: 'ignore' });
    const built = join(homedir(), `Library/Caches/kasnak-fingers-${this.device}`);
    this.test = spawn('xcodebuild', ['test', '-project', 'Fingers.xcodeproj', '-scheme', 'Fingers', '-destination', `id=${this.id}`, '-derivedDataPath', built], {
      cwd: project, env: { ...process.env, TEST_RUNNER_PORT: String(this.server.address().port) }, stdio: ['ignore', 'pipe', 'pipe'],
    });
    mkdirSync(join(here, 'out'), { recursive: true });
    const log = createWriteStream(join(here, 'out', `fingers-${this.device}.log`));
    this.test.stdout.pipe(log);
    this.test.stderr.pipe(log);
    await until('the fingers (see out/fingers-*.log)', () => this.#hand || this.test.exitCode !== null, 300000);
    if (!this.#hand) throw new Error('the UI test did not start, see out/fingers-*.log');
    this.ended = new Promise((_, no) => this.test.once('exit', () => no(new Error('the UI test ended, see out/fingers-*.log'))));
    this.ended.catch(() => {});
  }
  #next() {
    if (!this.#hand || !this.#orders.length) return;
    const { order, resolve } = this.#orders.shift();
    this.#answer = resolve;
    const res = this.#hand;
    this.#hand = null;
    res.end(JSON.stringify(order));
  }
  order(order) {
    return Promise.race([this.ended, new Promise((resolve, reject) => {
      const t = setTimeout(() => reject(new Error(`the fingers do not answer: ${JSON.stringify(order)}`)), 120000);
      this.#orders.push({ order, resolve: (a) => { clearTimeout(t); a.error ? reject(new Error(a.error)) : resolve(a); } });
      this.#next();
    })]);
  }

  /** A fresh installation, as `start` in browser.mjs. */
  async start({ language = 'en-GB', sideways = false, files = [] } = {}) {
    this.close0();
    if (this.folded || this.test.exitCode !== null) { // see key(); XCTest gives up after a move it cannot make
      await this.close();
      await this.boot();
    }
    this.folded = this.keyboardOpen = false;
    try { simctl('terminate', this.id, BUNDLE); } catch { /* it was not running */ }
    try { simctl('uninstall', this.id, BUNDLE); } catch { /* it was not there */ }
    for (const f of this.#stored()) rmSync(f);
    simctl('install', this.id, this.bundle);
    this.language = language;
    if (files.length && !this.#storage()) { // on a new simulator the Files app makes its folder when it is opened
      simctl('launch', this.id, 'com.apple.DocumentsApp');
      await until('the folder of the Files app', () => this.#storage(), 60000);
    }
    for (const f of files) writeFileSync(join(this.#storage(), basename(f)), readFileSync(f));
    await this.rotation(sideways);
    await this.again();
  }
  /** Start it again: a new process, what was saved stays. */
  async again() {
    this.close0();
    this.errors.length = 0;
    try { simctl('terminate', this.id, BUNDLE); } catch { /* it was not running */ }
    simctl('launch', this.id, BUNDLE, '-AppleLanguages', `(${this.language})`, '-AppleLocale', this.language.replace('-', '_'));
    await this.attach();
  }
  async attach() {
    this.inspector = new Inspector();
    // not a fault: WebKit's note that a size is told with the next picture
    this.inspector.onError = (text) => { if (!/^ResizeObserver loop/.test(text)) this.errors.push(text); };
    await this.inspector.open(simctl('getenv', this.id, 'RWI_LISTEN_SOCKET'), BUNDLE);
    await until('the app', () => this.ev(`!!document.querySelector('.kasnak-app:not([aria-busy])')`), 60000);
    await sleep(1500);
  }
  close0() { this.inspector?.close(); }
  ev(expression) { return this.inspector.ev(expression); }

  /** Leave the app for the home screen, and come back. */
  async home() { await this.order({ do: 'home' }); await sleep(1500); }
  async front() { await this.order({ do: 'front' }); await sleep(1500); }
  /** Another app hands over a file; `stopped` = Kasnak was not running. */
  async openFrom(file, { stopped = false } = {}) {
    this.close0();
    if (stopped) simctl('terminate', this.id, BUNDLE);
    simctl('openurl', this.id, pathToFileURL(resolve(file)).href);
    await sleep(2000);
    await this.attach();
  }

  async rotation(sideways) { this.sideways = sideways; await this.order({ do: 'rotate', sideways }); }
  async rotate(sideways = !this.sideways) {
    await this.rotation(sideways);
    await until('the page to turn', () => this.ev(`(innerWidth > innerHeight) === ${sideways}`));
    await sleep(1500);
  }

  // ---- fingers: a place in the page is a place on the screen, unless the keyboard pushed the page up

  // (below zero while the keyboard for numbers is open: then the page has not moved)
  async #up() { return this.ev(`Math.max(0, window.visualViewport?.offsetTop ?? 0)`); }
  async tap(x, y) { await this.order({ do: 'tap', x, y: y - (await this.#up()) }); await sleep(300); await this.settle(); }
  async taps(places) { for (const [x, y] of places) await this.tap(x, y); }
  async hold(x, y, seconds = 1) { await this.order({ do: 'hold', x, y: y - (await this.#up()), seconds }); await sleep(300); }
  async drag(x, y, x1, y1, { hold = 0.05 } = {}) {
    const up = await this.#up();
    await this.order({ do: 'drag', x, y: y - up, x1, y1: y1 - up, hold });
    await sleep(500);
    await this.settle();
  }
  async pinch(x, y, from, to) { await this.order({ do: 'pinch', x, y: y - (await this.#up()), from, to }); await sleep(600); }
  async type(text) { await this.order({ do: 'type', text }); await sleep(500); }
  /** After a key of a real keyboard the one on the screen stays away until the next boot, so what fingers can do goes without. */
  async key(key, { ctrl = false, shift = false } = {}) {
    if (!shift && key === 'Enter' && !ctrl) {
      await this.order({ do: 'return' });
      await sleep(500);
      return this.settle();
    }
    if (!shift && key === 'a' && ctrl && (await this.typing())) return this.selectAll();
    if (key === 'Escape') return this.ev(`document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })), 0`);
    this.folded = true;
    await this.order({ do: 'key', key: { Enter: '\r', Escape: '\u001b', Delete: '\u007f', Backspace: '\b', Tab: '\t' }[key] ?? key, ctrl, shift });
    await sleep(400);
  }

  /** The on-screen keyboard follows the focus; wait until it has come or gone. */
  async settle() {
    const typing = await this.typing().catch(() => false);
    if (typing === !!this.keyboardOpen) return;
    await until('the keyboard', async () => (await this.order({ do: 'keyboard' })).open === typing, 6000).catch(() => {});
    this.keyboardOpen = typing;
    await sleep(700);
  }

  // ---- the design and its files

  design() { return this.ev(`(async () => { const invoke = window.__TAURI_INTERNALS__.invoke; const { active } = await invoke('document_list'); return invoke('design', { doc: active }); })()`); }
  /** "On My iPhone" of the Files app. */
  #storage() {
    const groups = join(homedir(), 'Library/Developer/CoreSimulator/Devices', this.id, 'data/Containers/Shared/AppGroup');
    const name = (g) => execFileSync('plutil', ['-extract', 'MCMMetadataIdentifier', 'raw', join(groups, g, '.com.apple.mobile_container_manager.metadata.plist')]).toString().trim();
    const group = readdirSync(groups).filter((g) => existsSync(join(groups, g, 'File Provider Storage'))).find((g) => name(g) === 'group.com.apple.FileProvider.LocalStorage');
    return group && join(groups, group, 'File Provider Storage');
  }
  #stored() {
    const dir = this.#storage();
    const walk = (d) => readdirSync(d, { withFileTypes: true }).flatMap((e) => (e.name.startsWith('.') ? [] : e.isDirectory() ? walk(join(d, e.name)) : [join(d, e.name)]));
    return dir ? walk(dir) : [];
  }
  /** The newest file with this ending that the user saved. */
  savedFile(ending) {
    const [file] = this.#stored().filter((f) => f.toLowerCase().endsWith(ending) && statSync(f).size).sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs);
    return file ? { name: basename(file).normalize('NFC'), bytes: readFileSync(file) } : null; // Apple stores ü as u and two dots
  }

  // ---- windows of the system

  system(re, { seconds = 20, look = false, question = false, gone = false } = {}) { return this.order({ do: 'system', label: re.source, seconds, look, question, gone, apps: [BUNDLE, 'com.apple.DocumentsApp', 'com.apple.springboard'] }); }
  /** Does it go away within these seconds? */
  gone(re, seconds) { return this.system(re, { seconds, gone: true }).then(() => true, () => false); }
  async pickEntry(sel, entry) {
    const exactly = new RegExp('^' + entry.replace(/[.*+?^$()[\]{}|\\]/g, '\\$&') + '$');
    const at = await this.box(sel), high = await this.ev('innerHeight');
    const few = (await this.ev(`document.querySelector(${JSON.stringify(sel)}).options.length`)) < 8; // all of them on the screen; to pull beside such a list closes it
    let why = '';
    for (let i = 0, before; i < 8; i++) {
      // a long list scrolls; entries beyond its edges are found too, so bring it to the middle, or as far as it goes
      const e = await this.system(exactly, { seconds: 3, look: true }).catch((x) => { why ||= x.message; return null; });
      if (e && (e.y === before || (e.y > 50 && (few || e.y < high * 0.6)))) {
        await this.order({ do: 'tap', x: e.x, y: e.y + 20 });
        return sleep(800);
      }
      before = e?.y;
      const way = e && e.y <= 50 ? 1 : -1;
      await this.order({ do: 'drag', x: at.x + at.w / 2, y: high * (0.5 - way * 0.15), x1: at.x + at.w / 2, y1: high * (0.5 + way * 0.15), speed: 200 });
      await sleep(800);
    }
    throw new Error(`no "${entry}" in the list: ${why.slice(-600)}`);
  }
  /** The system's file picker. */
  async pickFile(re) {
    // on an iPad the page stays beside the window: a tab with the name of the file would be taken for the file
    const page = (hidden) => this.ev(`document.querySelector('.kasnak-app').ariaHidden = ${hidden || null}, 0`);
    await this.system(/^(Recents|Browse)$/, { seconds: 10, look: true }).catch(() => {});
    await page(true);
    await this.#pickFile(re).finally(() => page(false));
  }
  async #pickFile(re) {
    // it opens where it was last time; on a new device that is an empty "Recents", and an iPad has no "Browse"
    let file = null;
    for (const way of [/^Browse$/, /^On My iP(hone|ad)$/, null]) {
      file = await this.system(re, { seconds: way ? 4 : 20, look: true }).catch((e) => { if (!way) throw e; return null; });
      if (file) break;
      await this.system(way, { seconds: 4 }).catch(() => {});
    }
    const wide = await this.ev('innerWidth'), high = await this.ev('innerHeight');
    for (let i = 0; i < 5 && file.y > high - 60; i++) { // it is further down
      await this.order({ do: 'drag', x: wide / 2, y: high * 0.7, x1: wide / 2, y1: high * 0.35, speed: 200 });
      await sleep(800);
      file = await this.system(re, { look: true });
    }
    // its picture, a tap on the name does nothing: above the name, or at the top when the whole tile was found
    for (let i = 0; i < 3; i++) { // on a slow iPad the first tap can do nothing
      await this.order({ do: 'tap', x: file.x, y: file.y + (file.h > 80 ? 45 : -45) });
      // some versions want "Open" as well; not when the window is gone, or the app's own "Open" gets the tap
      if ((await this.gone(/^(Recents|Browse)$/, 3)) || (await this.system(/^Open$/, { seconds: 2 }).catch(() => null))) break;
    }
    await sleep(1000);
  }
  /** The system's save window: take its folder and name; a file of that name stays, too. */
  async confirmSave() {
    await this.system(/^(Save|Move)$/);
    for (let i = 0; i < 12; i++) { // the question about a file of that name can come late, and the first tap too early
      await this.system(/^Keep Both$/, { seconds: 2, question: true }).catch(() => i && this.system(/^(Save|Move)$/, { seconds: 1 }).catch(() => {}));
      await sleep(1000);
      // the window is closed and the page is back; the window still slides away
      if ((await this.gone(/^(Tags|Keep Both)$/, 1)) && (await this.system(/ — Kasnak$/, { seconds: 2, look: true }).catch(() => null))) return sleep(700);
    }
  }

  async shot(file) { writeFileSync(file, Buffer.from((await this.order({ do: 'shot' })).png, 'base64')); }
  async close() {
    this.close0();
    this.order({ do: 'end' }).catch(() => {});
    await Promise.race([this.ended.catch(() => {}), sleep(20000)]);
    this.test.kill();
    this.server.close();
    simctl('shutdown', this.id);
  }
}
