// Visual check page: `pnpm --filter @kasnak/elements demo` (vite, port 5204).
// Every built-in element, every frame fitted around a wide and a tall box, and every monogram
// layout with its sample initials (estimated letter sizes). URL parameters: ?tr=1, &dark=1.

import { CATEGORIES, CATEGORY_NAMES, ELEMENTS, FRAMES, MONOGRAM_LAYOUTS, THREADS, buildMonogram, getElement, layoutFont, plainThread, previewSvg } from '../src/index';
import type { KObject, Thread } from '@kasnak/engine-api';

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;
const params = new URLSearchParams(location.search);
const tr = $<HTMLInputElement>('tr');
const dark = $<HTMLInputElement>('dark');
tr.checked = params.get('tr') === '1';
dark.checked = params.get('dark') === '1';

const img = (objects: KObject[], threads: Thread[]) => `<img alt="" src="data:image/svg+xml;charset=utf-8,${encodeURIComponent(previewSvg(objects, threads))}">`;
const card = (pic: string, title: string, sub: string) => `<figure><div class="pv">${pic}</div><figcaption><b>${title}</b><br>${sub}</figcaption></figure>`;

function render() {
  document.body.classList.toggle('dark', dark.checked);
  const lang = tr.checked ? 'tr' : 'en';
  let html = '';
  for (const cat of CATEGORIES) {
    const list = ELEMENTS.filter((e) => e.category === cat && e.objects.length);
    if (!list.length) continue;
    html += `<h2>${CATEGORY_NAMES[cat][lang]}</h2><main>`;
    for (const e of list) {
      html += card(img(e.objects, e.threads), e.name[lang], `${e.size.width.toFixed(0)} × ${e.size.height.toFixed(0)} mm · ${e.objects.length} objects · ${e.threads.length} thread(s)${e.role ? ` · ${e.role}` : ''}`);
    }
    html += '</main>';
  }
  html += `<h2>${lang === 'tr' ? 'Sığdırılmış çerçeveler' : 'Fitted frames'} (60 × 14, 18 × 40 mm)</h2><main>`;
  for (const f of FRAMES) {
    for (const box of [
      { width: 60, height: 14 },
      { width: 18, height: 40 },
    ]) {
      const b = f.build({ ...box, margin: f.margin });
      html += card(img(b.objects, b.threads), f.name[lang], `${(b.bounds.max.x - b.bounds.min.x).toFixed(1)} × ${(b.bounds.max.y - b.bounds.min.y).toFixed(1)} mm`);
    }
  }
  html += `</main><h2>${CATEGORY_NAMES.monograms[lang]}</h2><main>`;
  const fonts = ['kasnak-sans', 'kasnak-block', 'kasnak-script', 'kasnak-serif', 'kasnak-slab', 'kasnak-geometric'];
  for (const l of MONOGRAM_LAYOUTS) {
    const m = buildMonogram(
      {
        layout: l.id,
        letters: l.sample,
        font: layoutFont(l, fonts),
        height: 30,
        ornament: l.ornament,
        frame: l.frame,
        colours: { letters: plainThread(THREADS.navy), accent: plainThread(THREADS.wine), ornament: null, frame: plainThread(THREADS.gold) },
      },
      { box: () => null, element: getElement },
    );
    html += card(img(m.objects, m.threads), l.name[lang], l.hint[lang]);
  }
  html += '</main>';
  $('out').innerHTML = html;
  $('status').textContent = `${ELEMENTS.length} entries`;
}

tr.addEventListener('change', render);
dark.addEventListener('change', render);
render();
