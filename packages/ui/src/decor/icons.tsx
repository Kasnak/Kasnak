// ui-decor (K5): small line pictures for the decorative tools (original drawings, currentColor,
// decorative: the control's text is the accessible name).

import type { ReactNode } from 'react';

const Svg = ({ children, w = 24, h = 24 }: { children: ReactNode; w?: number; h?: number }) => (
  <svg className="k-ico" width={w} height={h} viewBox={`0 0 ${w} ${h}`} fill="none" stroke="currentColor" strokeWidth={1.4} strokeLinecap="round" strokeLinejoin="round" aria-hidden focusable="false">
    {children}
  </svg>
);

const box = <rect x={3} y={3} width={18} height={18} rx={3} strokeOpacity={0.45} />;

/** Stitch-type tiles of the motif kinds (OS-09, FS-10). */
export const MOTIF_STITCH_ICONS = {
  motif_run: (
    <Svg>
      <path d="M2 16h2" />
      <path d="M4 16c1-4 4-6 6-4s-1 4-2 4h2M10 16c1-4 4-6 6-4s-1 4-2 4h2M16 16c1-4 4-6 6-4" />
    </Svg>
  ),
  motif_fill: (
    <Svg>
      {box}
      <path d="M7 9.5l1.5-2 1.5 2-1.5 2zM14 9.5l1.5-2 1.5 2-1.5 2zM10.5 16l1.5-2 1.5 2-1.5 2z" />
    </Svg>
  ),
} as const;

export const LinkIcons = {
  mirror: (
    <Svg>
      <path d="M12 3v18" strokeDasharray="2 2" />
      <path d="M9 7L4 12l5 5zM15 7l5 5-5 5z" />
    </Svg>
  ),
  wreath: (
    <Svg>
      <circle cx={12} cy={12} r={1.2} />
      <circle cx={12} cy={5} r={2} />
      <circle cx={18} cy={9} r={2} />
      <circle cx={16} cy={17} r={2} />
      <circle cx={8} cy={17} r={2} />
      <circle cx={6} cy={9} r={2} />
    </Svg>
  ),
  array: (
    <Svg>
      <rect x={3} y={3} width={7} height={7} rx={1.5} />
      <rect x={14} y={3} width={7} height={7} rx={1.5} />
      <rect x={3} y={14} width={7} height={7} rx={1.5} />
      <rect x={14} y={14} width={7} height={7} rx={1.5} />
    </Svg>
  ),
};
