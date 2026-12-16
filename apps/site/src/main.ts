import { LEAVES, TR, UI, type Lang } from './i18n';
import MACHINES from './machines.json';
import { latestAssets, osOf, type Asset, type Assets, type Kind } from './releases';
import { isRunning, setRunning, Sewer, startSewing, still, stitchesOf, THREAD } from './sew';

const $ = <T extends Element = HTMLElement>(s: string, r: ParentNode = document) => r.querySelector<T>(s)!;
const $$ = <T extends Element = HTMLElement>(s: string, r: ParentNode = document) => [...r.querySelectorAll<T>(s)];
const root = document.documentElement;
const save = (k: string, v: string) => { try { localStorage.setItem(`kasnak-site:${k}`, v); } catch { /* private mode: the choice lasts for this visit */ } };

let lang = root.lang as Lang;
const ui = () => UI[lang];
const num = (n: number, digits = 0) => n.toLocaleString(lang, { minimumFractionDigits: digits, maximumFractionDigits: digits });

// ----- the flowers along the bottom, added before sewing starts; smaller on a phone so they stand apart
const small = innerWidth <= 760 ? 0.62 : 1;
$('#garden').innerHTML = ([['karanfil', 1, 3.4, 0, 0.8], ['lale', 18, 3, 0, 0.74], ['karanfil', 35, 2.4, 1, 0.7], ['lale', 50, 2.5, 2, 0.86], ['karanfil', 65, 3, 2, 0.78], ['lale', 82, 3.4, 1, 0.7]] as const)
  .map(([n, x, k, way, at]) => `<span class="sew" data-sew="${n}" data-scale="${k * small}" data-way="${way}" data-start="${at}" data-loop style="left:${x}%"></span>`).join('');

startSewing();
const sewer = (id: string) => Sewer.all.find((s) => s.el.id === id)!;

// ----- hero counter
const hero = sewer('hero-sew');
hero.onstitch = (i, color) => { $('#count-now').textContent = num((i / hero.count) * hero.design!.drops); $('#count-spool').style.setProperty('--c', color); };

// ----- type a name
const FONTS = [['kasnak-geometric', 'Geometric', 'Geometrik'], ['kasnak-script', 'Script', 'El yazısı'], ['kasnak-rounded', 'Rounded', 'Yuvarlak'], ['kasnak-serif', 'Serif', 'Tırnaklı'], ['kasnak-block', 'Block', 'Blok']];
const THREADS: [string, string, string][] = [[THREAD.nar, 'Pomegranate red', 'Nar kırmızısı'], [THREAD.indigo, 'Indigo', 'Çivit mavisi'], [THREAD.teal, 'Teal', 'Petrol yeşili'], [THREAD.gold, 'Gold', 'Altın'], [THREAD.satin, 'Orange', 'Turuncu']];
const demo = sewer('try-sew');
let madeName = 'Kasnak', made = { n: stitchesOf('name'), w: 123, sec: 263 }, ticket = 0, engineReady = false;
const showStats = () => { $('#try-stats').innerHTML = `<b>${num(made.n)}</b> ${ui().stitches} <b>${num(made.w)} mm</b> ${ui().wide} <b>${num(made.sec / 60, 1)}</b> ${ui().min}`; demo.el.setAttribute('aria-label', ui().sewn(madeName)); };
async function sewTyped() {
  const text = $<HTMLInputElement>('#try-text').value.trim(), font = $<HTMLInputElement>('[name=font]:checked').value, mine = ++ticket;
  if (!text) { $('#try-stats').textContent = ui().tooLong; return; }
  const slow = setTimeout(() => { if (mine === ticket && !engineReady) $('#try-stats').textContent = ui().loading; }, 250);
  try {
    const { sewName } = await import('./engine');
    const r = await sewName(text, font);
    engineReady = true;
    if (mine !== ticket) return; // a newer name is on its way
    if (!r.design.st.length) { $('#try-stats').textContent = ui().tooLong; return; }
    madeName = text;
    made = { n: r.design.drops, w: r.design.w, sec: r.seconds };
    demo.el.dataset.sew = '';
    demo.set(r.design);
    showStats();
  } catch (err) {
    console.error(err);
    if (mine === ticket) $('#try-stats').textContent = ui().failed;
  } finally {
    clearTimeout(slow);
  }
}
let typing = 0;
$('#try-text').oninput = () => { clearTimeout(typing); typing = window.setTimeout(sewTyped, 450); };
$('#try-form').onsubmit = (e) => { e.preventDefault(); clearTimeout(typing); void sewTyped(); };
$('#try-fonts').onchange = () => void sewTyped();
$('#try-threads').onchange = (e) => demo.paint((e.target as HTMLInputElement).value);
demo.paint(THREAD.nar);

// ----- one leaf, eight stitches
let leaf = 0;
const leafSewer = sewer('leaf-sew');
const leafText = () => {
  const l = LEAVES[leaf], [name, text] = l[lang];
  $('#leaf-name').textContent = name; $('#leaf-text').textContent = text;
  $('#leaf-data').textContent = `${num(stitchesOf(l.id))} ${ui().stitches}, ${num(l.min, 1)} ${ui().min}`;
};
$('#leaf-list').onchange = (e) => { leaf = +(e.target as HTMLInputElement).value; leafText(); void leafSewer.show(LEAVES[leaf].id); };

// ----- three steps, one picture
const tabs = $$<HTMLButtonElement>('#steps button');
const showShot = () => {
  const name = tabs.find((t) => t.ariaSelected === 'true')!.dataset.shot as keyof (typeof UI)['en']['shots'], img = $<HTMLImageElement>('#shot');
  img.src = `./img/${name}-${lang}.webp`; img.alt = ui().shots[name];
};
const choose = (t: HTMLButtonElement) => { tabs.forEach((x) => { x.ariaSelected = String(x === t); x.tabIndex = x === t ? 0 : -1; }); showShot(); };
tabs.forEach((t, i) => {
  t.onclick = () => choose(t);
  t.onkeydown = (e) => {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (step) { e.preventDefault(); const n = tabs[(i + step + tabs.length) % tabs.length]; n.focus(); choose(n); }
  };
});

// ----- machine finder
const PAGE = 8;
const plain = (s: string) => s.toLocaleLowerCase('en').normalize('NFD').replace(/[̀-ͯ\s-]/g, '').replace(/ı/g, 'i');
const index = MACHINES.map((m) => plain(m[0] + m[1]));
let limit = PAGE;
function find() {
  const words = $<HTMLInputElement>('#ma-q').value.split(/\s+/).map(plain).filter(Boolean);
  const hits = MACHINES.filter((_, i) => words.every((w) => index[i].includes(w)));
  $('#ma-count').textContent = hits.length ? ui().found(hits.length) : ui().none;
  const rows = $('#ma-rows');
  rows.replaceChildren(...hits.slice(0, limit).map(([brand, model, formats, hoop]) => {
    const tr = document.createElement('tr');
    for (const [i, text] of [`${brand} ${model}`, formats.split(' ').join(', '), hoop || '–'].entries()) { const td = document.createElement('td'); td.textContent = text; if (i) td.className = 'mono'; tr.append(td); }
    return tr;
  }));
  $('#ma-more')?.remove();
  if (hits.length > limit) {
    const b = document.createElement('button');
    b.id = 'ma-more'; b.type = 'button'; b.className = 'btn'; b.textContent = ui().more(hits.length - limit);
    b.onclick = () => { limit = Infinity; find(); };
    $('.find').append(b);
  }
  $$('#ma-brands button').forEach((b) => b.setAttribute('aria-pressed', String(b.textContent === $<HTMLInputElement>('#ma-q').value)));
}
$('#ma-brands').innerHTML = [...new Set(MACHINES.map((m) => m[0]))].map((b) => `<button type="button" aria-pressed="false">${b}</button>`).join('');
$('#ma-brands').onclick = (e) => { const b = (e.target as Element).closest('button'); if (!b) return; const q = $<HTMLInputElement>('#ma-q'); q.value = q.value === b.textContent ? '' : b.textContent!; limit = PAGE; find(); };
$('#ma-q').oninput = () => { limit = PAGE; find(); };

// ----- downloads
let assets: Assets = {};
const os = osOf(navigator.userAgent, navigator.maxTouchPoints);
const mb = (a: Asset) => `${num(a.bytes / 1e6)} MB`;
function downloads() {
  $$<HTMLAnchorElement>('[data-asset]').forEach((a) => { const f = assets[a.dataset.asset as Kind]; if (f) a.href = f.url; });
  $$('[data-size]').forEach((s) => { const a = assets[s.dataset.size as Kind]; s.textContent = a ? `${a.version}, ${mb(a)}` : ''; });
  const get = $<HTMLAnchorElement>('#get'), web = $('#try-web'), note = $('#get-note');
  if (os === 'phone') {
    get.hidden = true; web.classList.add('primary'); note.textContent = ui().phone;
    return;
  }
  const file = assets[({ win: 'exe', mac: 'dmg', linux: 'deb' } as const)[os]];
  get.textContent = ui().getFor({ win: 'Windows', mac: 'Mac', linux: 'Linux' }[os]);
  // Linux has two files, and the Mac app needs its first-start note: send those to the list
  get.href = os === 'win' && file ? file.url : '#download';
  note.textContent = (file ? ui().version(file.version, mb(file)) + ' ' : '') + ui().also[os];
}
void latestAssets().then((a) => { assets = a; downloads(); });

// ----- language, theme, pause
const EN = new Map<Element, string>();
const swap = (attr: string, read: (e: Element) => string, write: (e: Element, v: string) => void) => $$(`[${attr}]`).forEach((e) => {
  const key = e.getAttribute(attr)!;
  if (!EN.has(e)) EN.set(e, read(e));
  write(e, lang === 'tr' ? TR[key] : EN.get(e)!);
});
function labels() {
  const p = $('#pause'), t = $('#theme'), dark = root.dataset.theme === 'dark';
  p.hidden = still;
  p.title = p.ariaLabel = isRunning() ? ui().pause : ui().resume;
  $('path', p).setAttribute('d', isRunning() ? 'M6 4v10M12 4v10' : 'M6 3.5l8 5.5-8 5.5z');
  t.title = t.ariaLabel = dark ? ui().light : ui().dark;
  $('path', t).setAttribute('d', dark ? 'M9 6a3 3 0 100 6 3 3 0 000-6zM9 1.5V3M9 15v1.5M1.5 9H3M15 9h1.5M3.7 3.7l1 1M13.3 13.3l1 1M14.3 3.7l-1 1M4.7 13.3l-1 1' : 'M14.5 10.8A6 6 0 017.2 3.5a6 6 0 107.3 7.3z');
  $('meta[name=theme-color]').setAttribute('content', dark ? '#151412' : '#efebe3');
}
function translate() {
  root.lang = lang;
  document.title = ui().title;
  swap('data-t', (e) => e.innerHTML, (e, v) => { e.innerHTML = v; });
  swap('data-t-label', (e) => e.getAttribute('aria-label')!, (e, v) => e.setAttribute('aria-label', v));
  swap('data-t-alt', (e) => e.getAttribute('alt')!, (e, v) => e.setAttribute('alt', v));
  const other = $('#lang');
  other.textContent = lang === 'en' ? 'Türkçe' : 'English'; other.lang = lang === 'en' ? 'tr' : 'en';
  const pick = (name: string, i: number) => $<HTMLInputElement>(`[name=${name}]:checked`)?.value ?? String(i);
  const font = pick('font', 0), thread = pick('thread', 0), at = lang === 'en' ? 1 : 2;
  $('#try-fonts').innerHTML = FONTS.map((f, i) => `<label><input type="radio" name="font" value="${f[0]}"${font === f[0] || font === String(i) ? ' checked' : ''}><span>${f[at]}</span></label>`).join('');
  $('#try-threads').innerHTML = THREADS.map((t, i) => `<label title="${t[at]}"><input type="radio" name="thread" value="${t[0]}" aria-label="${t[at]}"${thread === t[0] || thread === String(i) ? ' checked' : ''}><span class="spool" style="--c:${t[0]}"></span></label>`).join('');
  $('#leaf-list').innerHTML = LEAVES.map((l, i) => `<label><input type="radio" name="leaf" value="${i}"${i === leaf ? ' checked' : ''}><span>${l[lang][0]}</span></label>`).join('');
  $('#count-all').textContent = num(stitchesOf('demet'));
  showStats(); leafText(); showShot(); find(); downloads(); labels();
}
$('#lang').onclick = () => { lang = lang === 'en' ? 'tr' : 'en'; save('lang', lang); translate(); };
$('#theme').onclick = () => { root.dataset.theme = root.dataset.theme === 'dark' ? 'light' : 'dark'; save('theme', root.dataset.theme); labels(); };
$('#pause').onclick = () => { setRunning(!isRunning()); labels(); };
translate();
