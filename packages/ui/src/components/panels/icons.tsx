// Small line pictures for the panel's visual choosers: stitch types, run styles, open-fill
// patterns, satin corners and appliqué covers. Original drawings, `currentColor`, decorative
// (the tile's text is the accessible name).

import type { ReactNode } from 'react';
import type { AppliqueCover, CornerStyle, OpenPattern, RunStyleName, StitchKindName } from '@kasnak/engine-api';
import { MOTIF_STITCH_ICONS } from '../../decor/icons'; // ui-decor (K5)

const Svg = ({ children, w = 24, h = 24 }: { children: ReactNode; w?: number; h?: number }) => (
  <svg className="k-ico" width={w} height={h} viewBox={`0 0 ${w} ${h}`} fill="none" stroke="currentColor" strokeWidth={1.4} strokeLinecap="round" strokeLinejoin="round" aria-hidden focusable="false">
    {children}
  </svg>
);

const box = <rect x={3} y={3} width={18} height={18} rx={3} strokeOpacity={0.45} />;

export const STITCH_ICONS: Partial<Record<StitchKindName, ReactNode>> = {
  fill: (
    <Svg>
      {box}
      <path d="M3 9l6-6M3 15l12-12M3 21l18-18M9 21l12-12M15 21l6-6" />
    </Svg>
  ),
  satin: (
    <Svg>
      <path d="M5 4v16M19 4v16" strokeOpacity={0.45} />
      <path d="M5 5l14 2-14 2 14 2-14 2 14 2-14 2 14 2" />
    </Svg>
  ),
  run: (
    <Svg>
      <path d="M3 17l3-3M8 12l3-3M13 10l4-1M19 9l2 0" />
      <circle cx={3} cy={17} r={0.8} fill="currentColor" />
      <circle cx={21} cy={9} r={0.8} fill="currentColor" />
    </Svg>
  ),
  contour: (
    <Svg>
      <rect x={3} y={3} width={18} height={18} rx={4} />
      <rect x={7} y={7} width={10} height={10} rx={3} />
      <rect x={10.5} y={10.5} width={3} height={3} rx={1} />
    </Svg>
  ),
  applique: (
    <Svg>
      <rect x={4} y={4} width={16} height={16} rx={2} strokeWidth={2.4} />
      <rect x={8} y={8} width={8} height={8} rx={1} strokeDasharray="2 2" />
    </Svg>
  ),
  stipple: (
    <Svg>
      {box}
      <path d="M5 7c3-3 5 3 8 0s4-3 6 0c-2 3-6 2-8 5s2 4 5 2 3 3 1 5c-3 1-5-2-8-1s-3-2-4-4c1-2 3-1 4-3" />
    </Svg>
  ),
  cross: (
    <Svg>
      {box}
      <path d="M6 6l4 4M10 6l-4 4M14 6l4 4M18 6l-4 4M6 14l4 4M10 14l-4 4M14 14l4 4M18 14l-4 4" />
    </Svg>
  ),
  open_fill: (
    <Svg>
      {box}
      <path d="M5 8l3 3 3-3 3 3 3-3 3 3M5 15l3 3 3-3 3 3 3-3 3 3" />
    </Svg>
  ),
  // FS-20: crossing stripe bands
  tartan: (
    <Svg>
      {box}
      <path d="M3 8h18M3 10h18M3 16h18M8 3v18M10 3v18M16 3v18" />
    </Svg>
  ),
  // MA-12: open rows following the outline
  ripple: (
    <Svg>
      <rect x={3} y={3} width={18} height={18} rx={5} strokeDasharray="2.5 1.5" />
      <rect x={7.5} y={7.5} width={9} height={9} rx={3} strokeDasharray="2.5 1.5" />
    </Svg>
  ),
  // ui-decor (K5): motif run (OS-09), motif fill / column (FS-10, FS-11)
  ...MOTIF_STITCH_ICONS,
};

export const RUN_STYLE_ICONS: Record<RunStyleName, ReactNode> = {
  plain: (
    <Svg w={32} h={16}>
      <path d="M2 8h5M10 8h5M18 8h5M26 8h4" />
    </Svg>
  ),
  back: (
    <Svg w={32} h={16}>
      <path d="M2 7h8M8 9h8M14 7h8M20 9h8M26 7h4" />
    </Svg>
  ),
  stem: (
    <Svg w={32} h={16}>
      <path d="M2 11l6-5M6 11l6-5M10 11l6-5M14 11l6-5M18 11l6-5M22 11l6-5M26 11l4-3.4" />
    </Svg>
  ),
  blanket: (
    <Svg w={32} h={16}>
      <path d="M2 12h28M4 12V5M10 12V5M16 12V5M22 12V5M28 12V5" />
    </Svg>
  ),
  alternating: (
    <Svg w={32} h={16}>
      <path d="M2 8h5M18 8h5" />
      <path d="M10 8h5M26 8h4" strokeWidth={3} />
    </Svg>
  ),
  handmade: (
    <Svg w={32} h={16}>
      <path d="M2 8.5h4M8 7.5h6M16 8.8h3M21 7.6h5M28 8.4h2" />
    </Svg>
  ),
};

const clip = (children: ReactNode) => (
  <Svg>
    {box}
    {children}
  </Svg>
);

export const OPEN_PATTERN_ICONS: Record<OpenPattern, ReactNode> = {
  zigzag: clip(<path d="M5 8l2.3 3 2.3-3 2.3 3 2.3-3 2.3 3 2.3-3M5 15l2.3 3 2.3-3 2.3 3 2.3-3 2.3 3 2.3-3" />),
  comb: clip(<path d="M5 8h14M7 8v3M11 8v3M15 8v3M5 15h14M7 15v3M11 15v3M15 15v3" />),
  parallel: clip(<path d="M5 7h14M5 11h14M5 15h14M5 19h14" />),
  grid: clip(<path d="M6 9l3-3M6 15l9-9M6 19l13-13M11 19l8-8M16 19l3-3M6 9l10 10M6 6l13 13M11 6l8 8M16 6l3 3" />),
  coil: clip(<path d="M5 10c1-3 4-3 4 0s-3 2-2 0 3-3 5-1 0 3-1 2 3-4 5-2 1 3-1 2M5 17c1-3 4-3 4 0s-3 2-2 0 3-3 5-1 0 3-1 2 3-4 5-2 1 3-1 2" />),
  concentric: (
    <Svg>
      <circle cx={12} cy={12} r={9} />
      <circle cx={12} cy={12} r={5.5} />
      <circle cx={12} cy={12} r={2} />
    </Svg>
  ),
  string: clip(<path d="M5 8c2-2 3 2 5 0s3 2 5 0 3 2 4 0M5 13c2-2 3 2 5 0s3 2 5 0 3 2 4 0M5 18c2-2 3 2 5 0s3 2 5 0 3 2 4 0" />),
  lattice: clip(<path d="M5 6l14 14M5 13l7 7M12 6l7 7M19 6L5 20M12 6L5 13M19 13l-7 7" />),
};

export const CORNER_ICONS: Record<CornerStyle, ReactNode> = {
  fan: (
    <Svg>
      <path d="M4 20V8a4 4 0 014-4h12" strokeOpacity={0.45} />
      <path d="M9 20V10M4 9l6 1.5M5.5 5.5l5 4.5M9 4l1.6 5.6M20 9H10" />
    </Svg>
  ),
  mitre: (
    <Svg>
      <path d="M4 20V4h16M10 20V10h10" />
      <path d="M4 4l6 6" />
    </Svg>
  ),
  cap: (
    <Svg>
      <path d="M4 20V4h16M10 20V10h10" />
      <path d="M4 10h6" />
    </Svg>
  ),
  overlap: (
    <Svg>
      <path d="M4 20V4h6v16M4 10h16V4H4" />
    </Svg>
  ),
};

export const COVER_ICONS: Record<AppliqueCover, ReactNode> = {
  satin: (
    <Svg>
      <rect x={6} y={6} width={12} height={12} rx={1} strokeOpacity={0.45} />
      <path d="M4 4l2 3 2-3 2 3 2-3 2 3 2-3 2 3 2-3" />
    </Svg>
  ),
  blanket: (
    <Svg>
      <rect x={6} y={6} width={12} height={12} rx={1} strokeOpacity={0.45} />
      <path d="M4 5h16M6 5v4M10 5v4M14 5v4M18 5v4" />
    </Svg>
  ),
  triple_run: (
    <Svg>
      <rect x={6} y={6} width={12} height={12} rx={1} strokeOpacity={0.45} />
      <path d="M4 4h16" strokeWidth={2.6} />
    </Svg>
  ),
  none: (
    <Svg>
      <rect x={6} y={6} width={12} height={12} rx={1} strokeOpacity={0.45} />
      <path d="M4 4.5h16" strokeDasharray="1.5 2" />
    </Svg>
  ),
};
