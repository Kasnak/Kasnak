// Visual check page: `pnpm --filter @kasnak/garments demo` (vite, port 5191).
// Every item in three fabric colours with a sample rectangle at each placement.
// URL parameters: ?item=<id> (one item, large), &colors=hex,hex,hex, &dark=1, &placements=0.

import { GARMENTS, getGarment, placementCorners, type Garment } from '../src/index';

const $ = <T extends HTMLElement>(id: string): T => {
  const el = document.getElementById(id);
  if (!el) throw new Error(`missing #${id}`);
  return el as T;
};

const grid = $<HTMLDivElement>('grid');
const itemSelect = $<HTMLSelectElement>('item');
const custom = $<HTMLInputElement>('custom');
const showPlacements = $<HTMLInputElement>('placements');
const showMask = $<HTMLInputElement>('mask');
const darkPage = $<HTMLInputElement>('dark');
const status = $<HTMLSpanElement>('status');

const params = new URLSearchParams(location.search);
if (params.get('dark') === '1') darkPage.checked = true;
if (params.get('placements') === '0') showPlacements.checked = false;
if (params.get('mask') === '1') showMask.checked = true;

itemSelect.innerHTML = `<option value="">All items</option>${GARMENTS.map((g) => `<option value="${g.id}">${g.name.en}</option>`).join('')}`;
itemSelect.value = params.get('item') ?? '';

function overlay(g: Garment): string {
  const { width, height } = g.sizeMm;
  let out = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${height}">`;
  if (showPlacements.checked) {
    for (const p of g.placements) {
      const pts = placementCorners(p)
        .map((c) => `${c.x},${c.y}`)
        .join(' ');
      const s = Math.max(width, height) / 600;
      out += `<polygon points="${pts}" fill="#ff5a1f" fill-opacity="0.18" stroke="#ff5a1f" stroke-width="${1.2 * s}" stroke-dasharray="${4 * s} ${3 * s}"/>`;
      out += `<circle cx="${p.center.x}" cy="${p.center.y}" r="${2 * s}" fill="#ff5a1f"/>`;
      out += `<text x="${p.center.x}" y="${p.center.y - 4 * s}" font-size="${9 * s}" text-anchor="middle" fill="#c2410c" font-family="system-ui">${p.id}</text>`;
    }
  }
  return `${out}</svg>`;
}

function maskOverlay(g: Garment, color: string): string {
  if (!showMask.checked || !g.shadingMask) return '';
  // a flat "design" patch at every placement, with the shading mask drawn over it
  const { width, height } = g.sizeMm;
  // (the ui would composite the mask onto the stitch canvas with 'source-atop'; here: clip to the patches)
  const clipId = `patches-${g.id}-${color.replace(/[^a-z0-9]/gi, '')}`;
  let polys = '';
  for (const p of g.placements) {
    const pts = placementCorners(p)
      .map((c) => `${c.x},${c.y}`)
      .join(' ');
    polys += `<polygon points="${pts}"/>`;
  }
  const mask = g.shadingMask(color).replace(/width="[\d.]+mm" height="[\d.]+mm"/, `width="${width}" height="${height}"`);
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${height}">` +
    `<defs><clipPath id="${clipId}">${polys}</clipPath></defs>` +
    `<g fill="#f2c94c">${polys}</g><g clip-path="url(#${clipId})">${mask}</g></svg>`
  );
}

function render(): void {
  document.body.classList.toggle('dark', darkPage.checked);
  const one = itemSelect.value ? getGarment(itemSelect.value) : undefined;
  const list = one ? [one] : GARMENTS;
  grid.style.gridTemplateColumns = one ? '1fr' : 'repeat(auto-fill, minmax(560px, 1fr))';
  const started = performance.now();
  const colorParam = params.get('colors')?.split(',');
  grid.innerHTML = list
    .map((g) => {
      const palette = colorParam ?? ['#f7f7f4', '#1c1c1f', custom.value];
      const cells = palette
        .map(
          (c) =>
            `<div><div class="stage">${g.svg(c)}${maskOverlay(g, c)}${overlay(g)}</div><div class="swatch">${c}</div></div>`,
        )
        .join('');
      const b = g.itemBoundsMm;
      return `<section class="card" data-id="${g.id}"><h2>${g.name.en} · ${g.name.tr}</h2><div class="meta">${g.id} · ${g.category} · artboard ${g.sizeMm.width}×${g.sizeMm.height} mm · item ${Math.round(b.maxX - b.minX)}×${Math.round(b.maxY - b.minY)} mm · ${g.placements.length} placements</div><div class="row" style="grid-template-columns:repeat(${palette.length},1fr)">${cells}</div></section>`;
    })
    .join('');
  // &crop=x,y,w,h (mm): inspect a detail of every stage at a larger scale
  const crop = params.get('crop');
  if (crop) {
    const [x, y, w, h] = crop.split(',').map(Number);
    for (const svg of grid.querySelectorAll<SVGSVGElement>('.stage > svg')) {
      svg.setAttribute('viewBox', `${x} ${y} ${w} ${h}`);
      svg.removeAttribute('width');
      svg.removeAttribute('height');
    }
  }
  status.textContent = `${list.length} item(s), ${Math.round(performance.now() - started)} ms`;
}

for (const el of [itemSelect, custom, showPlacements, showMask, darkPage]) el.addEventListener('input', render);
render();
