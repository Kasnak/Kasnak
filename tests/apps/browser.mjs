// A phone or tablet in a headless Chromium on this computer: real touch events, the screen size of the
// device, and a stand-in for the on-screen keyboard (the page gets shorter while a text field has the focus,
// as Android and iPadOS do it). Speaks the DevTools protocol, like the Android app's web view, so the same
// scenarios run in both.
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readdirSync, rmSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { join } from 'node:path';
import { Page, sleep, until } from './page.mjs';

/** Screen sizes in CSS pixels, upright; `keyboard` = height of the on-screen keyboard upright and sideways. */
export const DEVICES = {
  phone: { w: 412, h: 915, dpr: 2, keyboard: [330, 285], ua: 'Mozilla/5.0 (Linux; Android 14; Pixel 7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Mobile Safari/537.36' },
  small: { w: 360, h: 640, dpr: 2, keyboard: [270, 200], ua: 'Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Mobile Safari/537.36' },
  tablet: { w: 820, h: 1180, dpr: 1, keyboard: [360, 420], ua: 'Mozilla/5.0 (Linux; Android 14; Pixel Tablet) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36' },
};

function chromium() {
  if (process.env.CHROMIUM) return process.env.CHROMIUM;
  const cache = process.platform === 'win32' ? join(homedir(), 'AppData/Local/ms-playwright') : process.platform === 'darwin' ? join(homedir(), 'Library/Caches/ms-playwright') : join(homedir(), '.cache/ms-playwright');
  const cached = existsSync(cache) ? readdirSync(cache).filter((d) => /^chromium_headless_shell-\d+$/.test(d)).sort().reverse().flatMap((d) => readdirSync(join(cache, d)).flatMap((sub) => ['chrome-headless-shell.exe', 'chrome-headless-shell', 'headless_shell'].map((f) => join(cache, d, sub, f)))) : [];
  const found = [...cached, 'C:/Program Files/Google/Chrome/Application/chrome.exe', 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '/usr/bin/google-chrome', '/usr/bin/chromium'].find((f) => existsSync(f));
  if (!found) throw new Error('No Chromium, Chrome or Edge found. Set CHROMIUM to its program file.');
  return found;
}

/** One browser per device; every `start` is a fresh installation. */
export async function openBrowser(url, deviceName) {
  const dir = mkdtempSync(join(tmpdir(), 'kasnak-test-'));
  const proc = spawn(chromium(), ['--headless', '--enable-unsafe-swiftshader', '--remote-debugging-port=0', `--user-data-dir=${dir}`, '--no-first-run', '--no-default-browser-check', '--hide-scrollbars', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
  let log = '';
  proc.stderr.on('data', (d) => (log += d));
  const port = await until('the browser', () => /127\.0\.0\.1:(\d+)/.exec(log)?.[1], 30000);
  const target = await until('a page', async () => (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((p) => p.type === 'page'));
  const app = new BrowserApp();
  Object.assign(app, { kind: 'browser', device: deviceName, size: DEVICES[deviceName], url, proc, dir });
  await app.connect(target.webSocketDebuggerUrl);
  await app.send('Page.enable');
  await app.send('Runtime.enable');
  await app.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
  await app.send('Page.addScriptToEvaluateOnNewDocument', { source: `(${asPhoneApp})()` });
  return app;
}

/** Runs in the page before it: the dev server hands out its engine, and here it is the one of the phone app (D-121). */
function asPhoneApp() {
  window.savedFiles = [];
  Object.defineProperty(window, '__kasnak', {
    configurable: true,
    set(engine) {
      Object.defineProperty(engine, 'platform', { value: 'mobile' });
      engine.host.saveFile = async ({ defaultName, data, path }) => {
        window.savedFiles.push({ name: defaultName, bytes: [...data] });
        return { name: defaultName, path: path ?? `/saved/${defaultName}` };
      };
      engine.host.onKeyboard = (listener) => {
        window.setKeyboard = listener;
        listener(!!window.hardware);
        return () => {};
      };
      Object.defineProperty(window, '__kasnak', { value: engine, writable: true });
    },
  });
}

class BrowserApp extends Page {
  keyboardOpen = false;
  hardware = false;

  /** A fresh installation: nothing saved, the device's language, upright or sideways. */
  async start({ language = 'en-GB', sideways = false } = {}) {
    Object.assign(this, { sideways, keyboardOpen: false, hardware: false });
    await this.send('Page.navigate', { url: 'about:blank' });
    await this.send('Storage.clearDataForOrigin', { origin: new URL(this.url).origin, storageTypes: 'all' });
    await this.send('Emulation.setUserAgentOverride', { userAgent: this.size.ua, platform: 'Linux armv8l', acceptLanguage: language });
    await this.metrics();
    await this.again();
  }

  /** Start it again: a new process, what was saved stays. */
  async again() {
    this.errors.length = 0;
    this.keyboardOpen = false;
    await this.metrics();
    await this.send('Page.navigate', { url: this.url });
    await until('the app', () => this.ev(`!!document.querySelector('.kasnak-app:not([aria-busy])')`), 60000);
    await sleep(500);
  }

  async metrics() {
    const { w: short, h: long, dpr, keyboard } = this.size;
    const [w, h] = this.sideways ? [long, short] : [short, long];
    await this.send('Emulation.setDeviceMetricsOverride', {
      width: w, height: this.keyboardOpen ? h - keyboard[this.sideways ? 1 : 0] : h, screenWidth: w, screenHeight: h, deviceScaleFactor: dpr, mobile: true,
      screenOrientation: this.sideways ? { type: 'landscapePrimary', angle: 90 } : { type: 'portraitPrimary', angle: 0 },
    });
  }

  /** The keyboard comes and goes with the focus, like on a device. */
  async settle() {
    const typing = !this.hardware && (await this.typing());
    if (typing === this.keyboardOpen) return;
    this.keyboardOpen = typing;
    await this.metrics();
    await sleep(250);
    // the system scrolls the field into what is left of the page
    if (typing) await this.ev(`document.activeElement?.scrollIntoViewIfNeeded?.()`);
    await sleep(150);
  }

  async rotate(sideways = !this.sideways) {
    this.sideways = sideways;
    await this.metrics();
    await sleep(500);
  }

  /** Connect or remove a real keyboard. */
  async keyboard(on) {
    this.hardware = on;
    await this.ev(`window.setKeyboard(${on})`);
    await this.settle();
    await sleep(200);
  }

  design() { return this.ev(`(async () => (await window.__kasnak.listDocuments())[0].design())()`); }

  /** The newest file with this ending that the user saved. */
  async savedFile(ending) {
    const file = await this.ev(`window.savedFiles.findLast((f) => f.name.toLowerCase().endsWith(${JSON.stringify(ending)})) ?? null`);
    return file && { name: file.name, bytes: Buffer.from(file.bytes) };
  }
  /** The list of a drop-down is a window of the system; a headless browser has none. */
  pickEntry(sel, entry) {
    return this.ev(`(() => { const s = document.querySelector(${JSON.stringify(sel)}); s.value = [...s.options].find((o) => o.text === ${JSON.stringify(entry)}).value; s.dispatchEvent(new Event('change', { bubbles: true })); s.blur(); })()`);
  }
  /** The system's save window: in the browser the file is saved at once. */
  async confirmSave() {}

  async close() {
    await this.send('Browser.close').catch(() => {});
    if (this.proc.exitCode === null) await Promise.race([new Promise((r) => this.proc.once('exit', r)), sleep(3000)]);
    this.proc.kill();
    await sleep(200);
    try { rmSync(this.dir, { recursive: true, force: true, maxRetries: 5 }); } catch { /* the browser still holds a file */ }
  }
}
