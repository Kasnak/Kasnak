// Public types of @kasnak/elements. Lengths are millimetres, Y down, (0, 0) = the element centre.

import type { FontRef, KObject, Point, Rect, Thread } from '@kasnak/engine-api';

export interface LocalizedName {
  en: string;
  tr: string;
}

/** Library categories, in display order. */
export type ElementCategory = 'ornaments' | 'nature' | 'symbols' | 'frames' | 'monograms';

/** Where the monogram designer puts an ornament relative to the letters. */
export type OrnamentRole = 'around' | 'above' | 'below' | 'sides';

/**
 * One library element: a `.kas`-compatible design fragment (palette + objects in sewing order)
 * with its names, category, search tags and the information the monogram designer needs.
 */
export interface ElementDef {
  /** Stable id, e.g. `kasnak.laurel-branch` (user elements: `my.<uuid>`). */
  id: string;
  name: LocalizedName;
  category: ElementCategory;
  /** Lower-case search words in English and Turkish. */
  tags: string[];
  /** Threads the objects use (`object.thread` indexes this list). */
  threads: Thread[];
  /** Objects centred on (0, 0), in sewing order. Empty for monogram layouts (built on demand). */
  objects: KObject[];
  /** Width × height of the artwork (mm). */
  size: { width: number; height: number };
  /** Ornaments: placement in the monogram designer. */
  role?: OrnamentRole;
  /** 'around' ornaments: the free area inside at the nominal size (centred, `dy` below the centre). */
  inner?: { width: number; height: number; dy?: number };
  /** Frames: the parametric frame (`FRAMES`) this entry was built from. */
  frame?: string;
  /** Monogram layouts: the layout id (`MONOGRAM_LAYOUTS`). */
  layout?: MonogramLayoutId;
  /** SPDX licence of the artwork. Built-ins: AGPL-3.0-or-later (original Kasnak work). */
  license: string;
}

// ----- frames (AR-17) ---------------------------------------------------------------------------------

export type FrameStitch = 'satin' | 'bean' | 'run';

export interface FrameOptions {
  /** Content box to frame (mm). */
  width: number;
  height: number;
  /** Centre of the content box; default (0, 0). */
  centre?: Point;
  /** Gap between the content and the frame's inner stitch edge (mm). */
  margin: number;
  /** Width of the main border (mm); default per frame. */
  border?: number;
  /** Main border stitch; default satin. */
  stitch?: FrameStitch;
  /**
   * Content points (design mm, e.g. its outlines) for a tighter fit of round and diagonal frames;
   * default the box corners.
   */
  points?: Point[];
  /** Thread of the frame; default the frame's own colour. */
  thread?: Thread;
  /** Id prefix for deterministic ids (built-in sample); default random UUIDs. */
  idPrefix?: string;
}

export interface BuiltFrame {
  objects: KObject[];
  threads: Thread[];
  /** Outer bounds of the frame (design mm). */
  bounds: Rect;
}

export interface FrameDef {
  id: string;
  name: LocalizedName;
  tags: string[];
  /** Default border width (mm) and margin (mm). */
  border: number;
  margin: number;
  /** Content box of the library sample (mm). */
  sample: { width: number; height: number };
  build(options: FrameOptions): BuiltFrame;
}

// ----- monograms (LT-20) ------------------------------------------------------------------------------

export type MonogramLayoutId = 'classic' | 'stacked' | 'circle' | 'single' | 'interlocked' | 'couple';

export interface MonogramLayoutDef {
  id: MonogramLayoutId;
  name: LocalizedName;
  /** One line about the layout. */
  hint: LocalizedName;
  tags: string[];
  /** Letters it takes (min … max). */
  letters: { min: number; max: number };
  /** Sample initials for previews. */
  sample: string;
  /** Font names in order of preference (the first one the engine has is used). */
  fonts: string[];
  /** Default frame id and ornament element id (null = none). */
  frame: string | null;
  ornament: string | null;
}

/** Ink box of one letter at 10 mm capital height, text object without transform (mm). */
export type LetterBox = Rect;

export interface MonogramColours {
  /** Main letters. */
  letters: Thread;
  /** Larger / front letter (classic middle, stacked big, interlocked front). */
  accent: Thread;
  /** Ornament; null = the element's own colours. */
  ornament: Thread | null;
  frame: Thread;
}

export interface MonogramInput {
  layout: MonogramLayoutId;
  /** Initials in display order. */
  letters: string;
  font: FontRef;
  /** Font of the smaller letters (classic, stacked); null = `font`. */
  sideFont?: FontRef | null;
  /** Capital height of the main letter (mm). */
  height: number;
  /** Ornament element id or null. */
  ornament: string | null;
  /** Frame id or null. */
  frame: string | null;
  frameMargin?: number;
  frameBorder?: number;
  frameStitch?: FrameStitch;
  colours: MonogramColours;
  /** Where the monogram's centre goes (design mm); default (0, 0). */
  centre?: Point;
}

export interface BuiltMonogram {
  objects: KObject[];
  threads: Thread[];
  /** Bounds of everything (design mm). */
  bounds: Rect;
  /** Ids of the letter objects. */
  letterIds: string[];
}
