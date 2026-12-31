// Several pictures side by side in one, to look at a run at a glance: node sheet.mjs out.png a.png b.png …
import { readFileSync, writeFileSync } from 'node:fs';
import { openBrowser } from './browser.mjs';
const [out, ...files] = process.argv.slice(2);
const p = await openBrowser('about:blank', 'phone', { keyboard: false });
const img = files.map((f) => `<figure><img src="data:image/png;base64,${readFileSync(f).toString('base64')}"><figcaption>${f.split(/[\\/]/).pop()}</figcaption></figure>`).join('');
await p.send('Emulation.setDeviceMetricsOverride', { width: files.length * 310 + 10, height: 720, deviceScaleFactor: 1, mobile: false });
await p.ev(`document.write(${JSON.stringify(`<style>body{margin:8px;display:flex;gap:10px;background:#888}figure{margin:0;width:300px}img{width:300px;display:block}figcaption{font:12px sans-serif;color:#fff}</style>${img}`)})`);
await p.ev(`Promise.all([...document.images].map((i) => i.decode()))`);
const { data } = await p.send('Page.captureScreenshot', { format: 'png' });
writeFileSync(out, Buffer.from(data, 'base64'));
await p.close();
process.exit(0);
