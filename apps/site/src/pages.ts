// The pages of the site and what search engines need of them. Each page has one address per language: the English one
// is written by hand, the Turkish one is made from it with the words of i18n.ts (Vite plugin, in dev and in the build).
// @ts-expect-error no Node types in this package; only Vite and the tests run this file
import { readFileSync } from 'node:fs';
import type { HtmlTagDescriptor, Plugin } from 'vite';
import { TR } from './i18n';
import MACHINES from './machines.json';

const SITE = 'https://kasnak.org';
/** English address -> Turkish address. The folder of an English address holds its index.html. */
export const PAGES: Record<string, string> = {
  '/': '/tr/',
  '/open-embroidery-files/': '/tr/nakis-dosyasi-acma/',
  '/machines/': '/tr/nakis-makineleri/',
  '/privacy/': '/tr/gizlilik/',
};
/** Kasnak's own pages elsewhere: they tell search engines which Kasnak this is. The footer links to the same ones. */
export const PROFILES = ['https://github.com/Kasnak/Kasnak', 'https://www.instagram.com/kasnakorg/', 'https://www.facebook.com/kasnakorg', 'https://www.threads.com/@kasnakorg', 'https://www.pinterest.com/kasnakorg/'];
export const fileOf = (path: string): string => `${path.slice(1)}index.html`;

/** Every machine in plain HTML, for readers and search engines alike. */
const machines = (): string => {
  const brands = [...new Set(MACHINES.map((m) => m[0]))];
  const row = (m: string[]) => `<tr><td>${m[0]} ${m[1]}</td><td class="mono">${m[2].split(' ').join(', ')}</td><td class="mono">${m[3] || '–'}</td></tr>`;
  const head = '<tr><th scope="col" data-t="ma.c1">Machine</th><th scope="col" data-t="ma.c2">Saves as</th><th scope="col" data-t="ma.c3">Largest hoop, mm</th></tr>';
  const id = (b: string) => b.toLowerCase().replace(/ /g, '-');
  return `<nav class="brands" data-t-label="mp.brands" aria-label="Brands">${brands.map((b) => `<a href="#${id(b)}">${b}</a>`).join('')}</nav>
${brands.map((b) => `<h2 id="${id(b)}">${b}</h2><div class="table"><table><thead>${head}</thead><tbody>${MACHINES.filter((m) => m[0] === b).map(row).join('')}</tbody></table></div>`).join('\n')}`;
};

/** What Kasnak is, for search engines. No rating and no version: we have none to give that stays true. */
const facts = (tr: boolean, description: string): string => JSON.stringify({
  '@context': 'https://schema.org',
  '@graph': [
    // the site's name in results; search engines read it from the home page only
    ...(tr ? [] : [{ '@type': 'WebSite', name: 'Kasnak', alternateName: 'Kasnak embroidery software', url: `${SITE}/` }]),
    {
      '@type': 'SoftwareApplication', name: 'Kasnak', description, url: SITE + (tr ? '/tr/' : '/'), image: `${SITE}/img/share.png`, inLanguage: tr ? 'tr' : 'en',
      applicationCategory: 'DesignApplication', operatingSystem: 'Windows, macOS, Linux, Android', isAccessibleForFree: true, offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' },
      license: 'https://www.gnu.org/licenses/agpl-3.0.html', downloadUrl: 'https://github.com/Kasnak/Kasnak/releases/latest', sameAs: PROFILES,
    },
  ],
});
const DATA = /(<script type="application\/ld\+json">)[\s\S]*?(<\/script>)/;

/** An English page as it is served: the other pages borrow the home page's header and footer. */
export function english(html: string, path: string, home: string): string {
  const part = (tag: string) => home.slice(home.indexOf(`<${tag}`), home.indexOf(`</${tag}>`) + tag.length + 3);
  return html
    .replace('<!-- shared -->', () => home.slice(home.indexOf('<!-- shared:'), home.indexOf('<!-- /shared -->')))
    .replace('<!-- header -->', () => part('header').replace('href="#top"', 'href="/"').replace(/href="#/g, 'href="/#').replace('href="/tr/"', `href="${PAGES[path]}"`))
    .replace('<!-- footer -->', () => part('footer'))
    .replace('<!-- machines -->', machines);
}

/** Its address in both languages; each page names itself and the other one. */
const addresses = (path: string): HtmlTagDescriptor[] => [
  ['canonical', '', path], ['alternate', 'en', path], ['alternate', 'tr', PAGES[path]], ['alternate', 'x-default', path],
].map(([rel, hreflang, href]) => ({ tag: 'link', injectTo: 'head' as const, attrs: { rel, ...(hreflang && { hreflang }), href: SITE + href } }));

/** The Turkish page. `data-t` marks an element's words, `data-t-label`, `-alt` and `-content` those in an attribute. */
export function turkish(html: string, path: string): string {
  const word = (key: string): string => {
    if (!(key in TR)) throw new Error(`No Turkish for "${key}" (src/i18n.ts)`);
    return TR[key];
  };
  let page = html
    .replace(/(<(\w+)[^>]*\sdata-t="([^"]+)"[^>]*>)[\s\S]*?(<\/\2>)/g, (_, open: string, _tag, key: string, close: string) => open + word(key) + close)
    .replace(/<[^>]*\sdata-t-(label|alt|content)="([^"]+)"[^>]*>/g, (tag, attr: string, key: string) =>
      tag.replace(new RegExp(`\\s(${attr === 'label' ? 'aria-label' : attr})="[^"]*"`), (_, name: string) => ` ${name}="${word(key).replace(/"/g, '&quot;')}"`))
    .replace('<html lang="en"', '<html lang="tr"')
    .replace(/-en\.webp"/g, '-tr.webp"')
    .replace(`href="${PAGES[path]}" hreflang="tr" lang="tr">Türkçe<`, 'href="~" hreflang="en" lang="en">English<')
    .replace(`rel="canonical" href="${SITE}${path}"`, `rel="canonical" href="${SITE}${PAGES[path]}"`)
    .replace(`property="og:url" content="${SITE}${path}"`, `property="og:url" content="${SITE}${PAGES[path]}"`)
    .replace('content="en_US"', 'content="tr_TR"')
    .replace(DATA, (_, open: string, close: string) => open + facts(true, TR['home.desc']) + close);
  for (const [en, tr] of Object.entries(PAGES)) page = page.replace(new RegExp(`href="${en}(?=["#])`, 'g'), `href="${tr}`);
  return page.replace('href="~"', `href="${path}"`);
}

export function pages(): Plugin {
  const home = (): string => readFileSync(new URL('../index.html', import.meta.url), 'utf8');
  return {
    name: 'kasnak-pages',
    config: () => ({ build: { rollupOptions: { input: Object.keys(PAGES).map(fileOf) } } }),
    transformIndexHtml: {
      order: 'pre',
      handler(html, ctx) {
        const path = ctx.path.replace(/index\.html$/, '');
        const tags = addresses(path);
        if (path === '/') tags.push({ tag: 'script', injectTo: 'head', attrs: { type: 'application/ld+json' }, children: facts(false, /name="description" content="([^"]*)"/.exec(html)![1]) });
        return { html: english(html, path, home()), tags };
      },
    },
    configureServer(server) {
      server.middlewares.use((req, res, next) => {
        const path = Object.keys(PAGES).find((p) => PAGES[p] === (req as { url?: string }).url?.replace(/\?.*/, ''));
        if (!path) return next();
        const html = readFileSync(new URL(`../${fileOf(path)}`, import.meta.url), 'utf8');
        server.transformIndexHtml(path, html).then((page) => { res.setHeader('Content-Type', 'text/html'); res.end(turkish(page, path)); }, next);
      });
    },
    generateBundle: {
      order: 'post',
      handler(_options, bundle) {
        for (const path of Object.keys(PAGES)) {
          const page = bundle[fileOf(path)];
          if (page?.type !== 'asset') throw new Error(`${path} is not in the build`);
          this.emitFile({ type: 'asset', fileName: fileOf(PAGES[path]), source: turkish(String(page.source), path) });
        }
        const urls = Object.entries(PAGES).flat().map((p) => `  <url><loc>${SITE}${p}</loc></url>\n`).join('');
        this.emitFile({ type: 'asset', fileName: 'sitemap.xml', source: `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls}</urlset>\n` });
      },
    },
  };
}
