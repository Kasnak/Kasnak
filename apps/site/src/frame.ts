// What every page has: the sewing, the flowers along the bottom, and the buttons of the header.
import { UI, type Lang } from './i18n';
import { isRunning, setRunning, startSewing, still } from './sew';

export const $ = <T extends Element = HTMLElement>(s: string, r: ParentNode = document) => r.querySelector<T>(s)!;
const root = document.documentElement;
const save = (k: string, v: string) => { try { localStorage.setItem(`kasnak-site:${k}`, v); } catch { /* private mode: the choice lasts for this visit */ } };

export const lang = root.lang as Lang; // each language has its own page (pages.ts)
export const ui = () => UI[lang];

// ----- the flowers along the bottom, added before sewing starts; smaller on a phone so they stand apart
const small = innerWidth <= 760 ? 0.62 : 1;
$('#garden').innerHTML = ([['karanfil', 1, 3.4, 0, 0.8], ['lale', 18, 3, 0, 0.74], ['karanfil', 35, 2.4, 1, 0.7], ['lale', 50, 2.5, 2, 0.86], ['karanfil', 65, 3, 2, 0.78], ['lale', 82, 3.4, 1, 0.7]] as const)
  .map(([n, x, k, way, at]) => `<span class="sew" data-sew="${n}" data-scale="${k * small}" data-way="${way}" data-start="${at}" data-loop style="left:${x}%"></span>`).join('');
startSewing();

// ----- theme, pause
function labels() {
  const p = $('#pause'), t = $('#theme'), dark = root.dataset.theme === 'dark';
  p.hidden = still;
  p.title = p.ariaLabel = isRunning() ? ui().pause : ui().resume;
  $('path', p).setAttribute('d', isRunning() ? 'M6 4v10M12 4v10' : 'M6 3.5l8 5.5-8 5.5z');
  t.title = t.ariaLabel = dark ? ui().light : ui().dark;
  $('path', t).setAttribute('d', dark ? 'M9 6a3 3 0 100 6 3 3 0 000-6zM9 1.5V3M9 15v1.5M1.5 9H3M15 9h1.5M3.7 3.7l1 1M13.3 13.3l1 1M14.3 3.7l-1 1M4.7 13.3l-1 1' : 'M14.5 10.8A6 6 0 017.2 3.5a6 6 0 107.3 7.3z');
  $('meta[name=theme-color]').setAttribute('content', dark ? '#151412' : '#efebe3');
}
$('#lang').onclick = () => save('lang', lang === 'en' ? 'tr' : 'en');
$('#theme').onclick = () => { root.dataset.theme = root.dataset.theme === 'dark' ? 'light' : 'dark'; save('theme', root.dataset.theme); labels(); };
$('#pause').onclick = () => { setRunning(!isRunning()); labels(); };
labels();
