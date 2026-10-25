// The built-in ornaments: original Kasnak artwork drawn here from a few numbers (no clip-art, no
// tracing). Digitizing choices follow common embroidery practice and the D-47 quality bar:
// satin columns with rungs for strokes, leaves, petals and dots (≤ 7 mm wide); tatami fills for
// larger areas; stems sewn after the leaves so travel between leaves hides under them (D-40);
// one or two threads per ornament so it sews with few colour changes.

import type { Point } from '@kasnak/engine-api';
import { defineElement, type Builder } from './kit/build';
import { flattenPath, polyPath, smoothPath } from './kit/path';
import { bentLine, diamond, dot, heartPoints, join, mirrorX, petal, spiral, starPoints, taper, veinedLeaf } from './kit/shapes';
import { add, mul, norm, polar, pt, resample, sub } from './kit/vec';
import type { ElementDef } from './types';

/** Dense points of a smooth curve through `points`. */
function curve(points: Point[], closed = false, steps = 10): Point[] {
  return flattenPath(smoothPath(points, closed), steps)[0].points;
}

const swap = (pts: Point[]): Point[] => pts.map((p) => ({ x: p.y, y: p.x }));

// ----- strokes and scrolls ------------------------------------------------------------------------------

/** A point-symmetric swash: curls at both ends, thick in the middle, two small leaves. */
export const flourish = defineElement({
  id: 'flourish',
  name: { en: 'Flourish', tr: 'Kıvrım süsü' },
  category: 'ornaments',
  tags: ['flourish', 'swash', 'swirl', 'underline', 'curl', 'kıvrım', 'süs', 'kuyruk', 'alt çizgi'],
  role: 'below',
  draw(b) {
    const curl = spiral(pt(-30, 2), 1.2, -420, 6, -90, 36);
    const wave = curve([pt(-30, -4), pt(-22, -6.2), pt(-14, -5.2), pt(-7, -1.8), pt(0, 0)]);
    // two halves meeting (slightly overlapped) at the thick middle: each column has one curl, so its
    // rails stay close in length and the satin keeps square to the stroke
    const half = join(curl, wave, [pt(0.7, 0.18)]);
    const width = (s: number) => 0.7 + 2.4 * Math.pow(Math.sin((Math.PI / 2) * Math.min(1, s * 1.01)), 1.4);
    b.column('Swash', 'gold', taper(half, width, { nodeSpacing: 1.4, rungEvery: 1 }));
    b.column('Swash', 'gold', taper(half.map((p) => ({ x: -p.x, y: -p.y })), width, { nodeSpacing: 1.4, rungEvery: 1 }));
    b.column('Leaf', 'gold', veinedLeaf(pt(-6, -3.3), pt(-12.6, -10.4), 3.2, 0.1));
    b.column('Leaf', 'gold', veinedLeaf(pt(6, 3.3), pt(12.6, 10.4), 3.2, 0.1));
  },
});

/** Mirror-symmetric C-scrolls meeting at a small diamond. */
export const scroll = defineElement({
  id: 'scroll',
  name: { en: 'Scroll', tr: 'Sarmal süs' },
  category: 'ornaments',
  tags: ['scroll', 'scrollwork', 'curl', 'baroque', 'sarmal', 'kıvrım', 'barok'],
  role: 'below',
  draw(b) {
    const arm = join(curve([pt(3, -2), pt(9, -6), pt(16, -6.6), pt(21.4, -4.6)]), spiral(pt(24, 1), 5.6, -116, 1.3, 230, 34));
    const width = (s: number) => 0.7 + 1.9 * Math.pow(Math.sin(Math.PI * s), 1.2);
    b.column('Scroll', 'navy', taper(mirrorX(arm), width, { nodeSpacing: 1.4, rungEvery: 1 }));
    b.column('Centre', 'navy', diamond(pt(0, -2.2), 4.4, 5.6));
    b.column('Scroll', 'navy', taper(arm, width, { nodeSpacing: 1.4, rungEvery: 1 }));
    b.column('Dot', 'navy', dot(pt(0, 3.6), 1.1));
  },
});

/** A corner piece (top left): two tapering arms ending in curls, a leaf and a dot. */
export const cornerSwirl = defineElement({
  id: 'corner-swirl',
  name: { en: 'Corner swirl', tr: 'Köşe kıvrımı' },
  category: 'ornaments',
  tags: ['corner', 'swirl', 'curl', 'border', 'köşe', 'kıvrım', 'çerçeve'],
  draw(b) {
    const arm = join(curve([pt(3.4, 3.4), pt(11, 2.2), pt(22, 2.6), pt(31.9, 5)]), spiral(pt(34, 10.2), 5.6, -112, 1.2, 208, 32));
    const width = (s: number) => 0.7 + 1.8 * (1 - s) * Math.min(1, s * 6 + 0.15);
    b.column('Leaf', 'navy', veinedLeaf(pt(4.6, 4.6), pt(16.5, 16.5), 4.2));
    b.column('Arm', 'navy', taper(arm, width, { nodeSpacing: 1.4, rungEvery: 1 }));
    b.column('Arm', 'navy', taper(swap(arm), width, { nodeSpacing: 1.4, rungEvery: 1 }));
    b.column('Dot', 'navy', dot(pt(1.4, 1.4), 1.25));
  },
});

/** A horizontal divider: tapering lines from a centre diamond, dots at the ends. */
export const divider = defineElement({
  id: 'divider',
  name: { en: 'Divider', tr: 'Ayraç' },
  category: 'ornaments',
  tags: ['divider', 'line', 'rule', 'separator', 'border', 'ayraç', 'çizgi', 'ayırıcı'],
  role: 'below',
  draw(b) {
    const line = (x0: number, x1: number) => taper(bentLine(pt(x0, 0), pt(x1, 0)), (s) => 0.55 + 1.5 * (1 - s), { nodeSpacing: 3 });
    b.column('Dot', 'navy', dot(pt(-41.5, 0), 1.3));
    b.column('Line', 'navy', line(-3.9, -38.6));
    b.column('Centre', 'navy', diamond(pt(0, 0), 6.2, 6.6));
    b.column('Line', 'navy', line(3.9, 38.6));
    b.column('Dot', 'navy', dot(pt(41.5, 0), 1.3));
  },
});

/** Ribbon banner: a gently arched band with notched tails and darker folds. */
export const ribbonBanner = defineElement({
  id: 'ribbon-banner',
  name: { en: 'Ribbon banner', tr: 'Kurdele bant' },
  category: 'ornaments',
  tags: ['ribbon', 'banner', 'scroll', 'label', 'name', 'kurdele', 'bant', 'pankart', 'etiket'],
  draw(b) {
    const arc = (x0: number, x1: number, yEnd: number, yMid: number, n = 12) =>
      Array.from({ length: n + 1 }, (_, i) => {
        const u = i / n;
        return pt(x0 + (x1 - x0) * u, yEnd + (yMid - yEnd) * (1 - (2 * u - 1) ** 2));
      });
    const k = 0.88; // 95 mm wide: fits a 100 mm hoop
    const sc = (pts: Point[]) => pts.map((p) => pt(p.x * k, p.y * k));
    const band = sc([...arc(-36, 36, -8, -11.5), ...arc(36, -36, 7, 3.5)]);
    const tail = sc([pt(-31, -2), pt(-54, -2), pt(-47.5, 5.75), pt(-54, 13.5), pt(-31, 13.5)]);
    const fold = sc([pt(-36, 7), pt(-31, 13.5), pt(-36, 13.5)]);
    b.fill('Tail', 'rose', tail, 0);
    b.fill('Tail', 'rose', mirrorX(tail).reverse(), 0);
    b.fill('Band', 'rose', band, 0);
    b.fill('Fold', 'wine', fold, 60);
    b.fill('Fold', 'wine', mirrorX(fold).reverse(), 120);
    b.satinLine('Band edge', 'wine', polyPath(band, true), 1.3);
  },
});

// ----- nature ----------------------------------------------------------------------------------------------

interface BranchOptions {
  centre: Point;
  radius: number;
  /** Start / end angle of the stem on its circle (degrees, clockwise on screen). */
  from: number;
  to: number;
  leaves: number;
  leafLength: [number, number];
  leafWidth: [number, number];
  /** First leaf on the outside (away from the circle centre). */
  outsideFirst: boolean;
}

/** Leaves (bases on the stem, pointing towards the tip, alternating sides) and the tapering stem. */
function branch(o: BranchOptions): { stem: Point[]; leaves: { base: Point; tip: Point; width: number; bend: number }[] } {
  const n = 40;
  const stem: Point[] = [];
  for (let i = 0; i <= n; i++) stem.push(polar(o.centre, o.radius, o.from + ((o.to - o.from) * i) / n));
  const dir = Math.sign(o.to - o.from) || 1;
  const leaves: { base: Point; tip: Point; width: number; bend: number }[] = [];
  for (let k = 0; k < o.leaves; k++) {
    const t = 0.12 + (0.76 * k) / Math.max(1, o.leaves - 1);
    const a = o.from + (o.to - o.from) * t;
    const p = polar(o.centre, o.radius, a);
    const rad = (a * Math.PI) / 180;
    const tangent = mul(pt(-Math.sin(rad), Math.cos(rad)), dir);
    const out = pt(Math.cos(rad), Math.sin(rad));
    const side = (k % 2 === 0) === o.outsideFirst ? 1 : -1;
    const normal = mul(out, side);
    const d = norm(add(mul(tangent, Math.cos((38 * Math.PI) / 180)), mul(normal, Math.sin((38 * Math.PI) / 180))));
    const L = o.leafLength[0] + (o.leafLength[1] - o.leafLength[0]) * t;
    const W = o.leafWidth[0] + (o.leafWidth[1] - o.leafWidth[0]) * t;
    const base = add(p, mul(normal, 0.35));
    // Bend each leaf a little back towards the stem direction, as real leaves hang.
    const turn = side * dir;
    leaves.push({ base, tip: add(base, mul(d, L)), width: W, bend: -0.07 * turn });
  }
  // Tip leaf continues the stem.
  const end = stem[stem.length - 1];
  const before = stem[stem.length - 3];
  const td = norm(sub(end, before));
  leaves.push({ base: end, tip: add(end, mul(td, o.leafLength[1] * 1.05)), width: o.leafWidth[1] * 0.95, bend: 0 });
  return { stem, leaves };
}

function drawBranch(b: Builder, br: ReturnType<typeof branch>, stemWidth: [number, number]) {
  for (const l of br.leaves) b.column('Leaf', 'leaf', veinedLeaf(l.base, l.tip, l.width, l.bend));
  b.column('Stem', 'leaf', taper(br.stem, (s) => stemWidth[0] + (stemWidth[1] - stemWidth[0]) * s, { nodeSpacing: 3 }));
}

/** An arched laurel branch with alternating leaves. */
export const laurelBranch = defineElement({
  id: 'laurel-branch',
  name: { en: 'Laurel branch', tr: 'Defne dalı' },
  category: 'nature',
  tags: ['laurel', 'branch', 'olive', 'leaves', 'sprig', 'defne', 'dal', 'zeytin', 'yaprak'],
  role: 'sides',
  draw(b) {
    const br = branch({ centre: pt(0, 70), radius: 70, from: -118, to: -64, leaves: 7, leafLength: [10.5, 7.2], leafWidth: [4.2, 3.1], outsideFirst: true });
    drawBranch(b, br, [2.2, 1.4]);
  },
});

/** Two laurel branches forming an open wreath, crossing at the bottom. */
export const laurelWreath = defineElement({
  id: 'laurel-wreath',
  name: { en: 'Laurel wreath', tr: 'Defne çelengi' },
  category: 'nature',
  tags: ['laurel', 'wreath', 'crest', 'award', 'olive', 'circle', 'defne', 'çelenk', 'taç', 'arma'],
  role: 'around',
  innerAt: { centre: pt(0, -1), width: 25, height: 25 },
  draw(b) {
    const br = branch({ centre: pt(0, 0), radius: 24, from: 80, to: 238, leaves: 7, leafLength: [9, 6.6], leafWidth: [3.8, 2.9], outsideFirst: true });
    drawBranch(b, br, [2, 1.3]);
    const mirrored = {
      stem: mirrorX(br.stem),
      leaves: br.leaves.map((l) => ({ ...l, base: pt(-l.base.x, l.base.y), tip: pt(-l.tip.x, l.tip.y), bend: -l.bend })),
    };
    drawBranch(b, mirrored, [2, 1.3]);
  },
});

/** Three satin leaves on a curved stem with two berries. */
export const leafSprig = defineElement({
  id: 'leaf-sprig',
  name: { en: 'Leaf sprig', tr: 'Yaprak demeti' },
  category: 'nature',
  tags: ['leaves', 'leaf', 'sprig', 'berry', 'botanical', 'yaprak', 'dal', 'meyve', 'bitki'],
  role: 'sides',
  draw(b) {
    b.column('Leaf', 'leaf', veinedLeaf(pt(-0.6, 6), pt(-14, -2), 6, 0.08));
    b.column('Leaf', 'leaf', veinedLeaf(pt(1.3, -3), pt(14, -11), 6, -0.08));
    b.column('Leaf', 'leaf', veinedLeaf(pt(1.6, -15), pt(2.6, -27), 4.6, 0.05));
    b.column('Stem', 'leaf', taper(curve([pt(0, 16), pt(-1, 8), pt(0.5, 0), pt(2, -8), pt(1.6, -15.5)]), (s) => 1.5 - 0.75 * s, { nodeSpacing: 3 }));
    b.column('Berry', 'rose', dot(pt(-2.5, 12.6), 1.7));
    b.column('Berry', 'rose', dot(pt(2.9, 9.4), 1.5));
  },
});

/** A five-petal flower with a satin centre. */
export const flower = defineElement({
  id: 'flower',
  name: { en: 'Flower', tr: 'Çiçek' },
  category: 'nature',
  tags: ['flower', 'blossom', 'petal', 'daisy', 'floral', 'çiçek', 'yaprak', 'papatya'],
  role: 'above',
  draw(b) {
    for (let k = 0; k < 5; k++) {
      const a = -90 + 72 * k;
      b.column('Petal', 'rose', petal(polar(pt(0, 0), 2.2, a), polar(pt(0, 0), 11.5, a), 6.6, 0.04));
    }
    b.column('Centre', 'gold', dot(pt(0, 0), 3));
  },
});

// ----- symbols -------------------------------------------------------------------------------------------

/** A heart-shaped vine with small leaves and a little heart at the top. */
export const heartWreath = defineElement({
  id: 'heart-wreath',
  name: { en: 'Heart wreath', tr: 'Kalp çelengi' },
  category: 'symbols',
  tags: ['heart', 'wreath', 'love', 'wedding', 'vine', 'kalp', 'çelenk', 'aşk', 'düğün', 'sevgi'],
  role: 'around',
  innerAt: { centre: pt(0, 1.5), width: 25, height: 22 },
  draw(b) {
    const vine = heartPoints(pt(0, 0), 52, 40);
    b.satinLine('Vine', 'leaf', smoothPath(vine, true), 1.8);
    // leaves every so often along the vine (uniform arc length), growing up from the bottom tip
    const loop = curve(vine, true, 8);
    const line = resample([...loop, loop[0]], 0.5);
    const n = line.length;
    const fractions = [0.09, 0.17, 0.25, 0.33, 0.41, 0.59, 0.67, 0.75, 0.83, 0.91];
    fractions.forEach((f, k) => {
      const i = Math.round(f * (n - 1));
      const p = line[i];
      const d = norm(sub(line[Math.min(n - 1, i + 3)], line[Math.max(0, i - 3)]));
      // outward normal of a clockwise outline (Y down) is the left-hand side of the direction
      const outN = pt(d.y, -d.x);
      const side = k % 2 === 0 ? 1 : -1;
      const up = f < 0.5 ? -1 : 1;
      const dirLeaf = norm(add(mul(d, 0.8 * up), mul(outN, 0.62 * side)));
      const base = add(p, mul(outN, 0.3 * side));
      b.column('Leaf', 'leaf', veinedLeaf(base, add(base, mul(dirLeaf, 7.4)), 3.4, -0.06 * side * up));
    });
    b.fill('Heart', 'rose', heartPoints(pt(0, -16), 9, 24), 45, true);
  },
});

/** One big star with a satin edge and two small stars. */
export const stars = defineElement({
  id: 'stars',
  name: { en: 'Stars', tr: 'Yıldızlar' },
  category: 'symbols',
  tags: ['star', 'stars', 'sparkle', 'night', 'yıldız', 'yıldızlar', 'parıltı'],
  role: 'above',
  draw(b) {
    b.fill('Star', 'gold', starPoints(pt(-16.5, -7.5), 6.2, 2.6, 5, -96), 90);
    b.fill('Star', 'gold', starPoints(pt(15.5, -9.5), 5, 2.1, 5, -84), 90);
    const big = starPoints(pt(0, 2), 11, 4.5);
    b.fill('Star', 'gold', big, 90);
    b.satinLine('Star edge', 'navy', polyPath(big, true), 0.9);
  },
});

/** A three-point crown with a satin band, balls and jewels. */
export const crown = defineElement({
  id: 'crown',
  name: { en: 'Crown', tr: 'Taç' },
  category: 'symbols',
  tags: ['crown', 'royal', 'king', 'queen', 'princess', 'taç', 'kraliyet', 'kral', 'kraliçe', 'prenses'],
  role: 'above',
  draw(b) {
    b.fill('Crown', 'gold', [pt(-15, 5), pt(-17.6, -8), pt(-9, -1.4), pt(0, -12), pt(9, -1.4), pt(17.6, -8), pt(15, 5)], 90);
    const top = curve([pt(-16, 3.5), pt(0, 2.4), pt(16, 3.5)], false, 6);
    const bottom = curve([pt(-16, 9.6), pt(0, 8.5), pt(16, 9.6)], false, 6);
    const pick = (pts: Point[], k: number) => pts[Math.round((k * (pts.length - 1)) / 4)];
    const a = [0, 1, 2, 3, 4].map((k) => pick(top, k));
    const bb = [0, 1, 2, 3, 4].map((k) => pick(bottom, k));
    b.column('Band', 'gold', { a, b: bb, rungs: a.map((p, i) => [p, bb[i]] as [Point, Point]) });
    b.column('Ball', 'gold', dot(pt(-18, -10.2), 1.7));
    b.column('Ball', 'gold', dot(pt(0, -14.3), 1.9));
    b.column('Ball', 'gold', dot(pt(18, -10.2), 1.7));
    b.column('Jewel', 'rose', dot(pt(-8, 6.2), 1.3));
    b.column('Jewel', 'rose', dot(pt(0, 5.8), 1.5));
    b.column('Jewel', 'rose', dot(pt(8, 6.2), 1.3));
  },
});

/** A filled heart with a satin edge. */
export const heart = defineElement({
  id: 'heart',
  name: { en: 'Heart', tr: 'Kalp' },
  category: 'symbols',
  tags: ['heart', 'love', 'valentine', 'kalp', 'aşk', 'sevgi'],
  draw(b) {
    const h = heartPoints(pt(0, 0), 22, 32);
    b.fill('Heart', 'rose', h, 45, true);
    b.satinLine('Heart edge', 'wine', smoothPath(h, true), 1.3);
  },
});

/** Every ornament in library order. */
export const ORNAMENTS: ElementDef[] = [flourish, scroll, cornerSwirl, divider, ribbonBanner, laurelBranch, laurelWreath, leafSprig, flower, heartWreath, stars, crown, heart];

