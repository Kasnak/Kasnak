// Smart-guide feedback (CV-06): thin magenta lines from what the point lines up with and a small
// label saying what it snapped to. Drawn by the K1 canvas layer (tools/marksOverlay.tsx).

import { memo } from 'react';
import { useTranslation } from 'react-i18next';
import type { Point } from '@kasnak/engine-api';
import type { SmartHint } from '../tools/snap';

const LINE = { stroke: 'var(--k1-snap)', strokeWidth: 1 };

export const SmartGuides = memo(function SmartGuides({ hint, toScreen }: { hint: SmartHint; toScreen: (p: Point) => Point }) {
  const { t } = useTranslation();
  // ray angles ('45°') are shown as they are, the rest are names
  const text = hint.labels.map((l) => (l.endsWith('°') ? l : t(`draw.snap.${l}`))).join(' · ');
  const at = toScreen(hint.at);
  return (
    <g className="k-smart-guides" pointerEvents="none">
      {hint.lines.map(([a, b], i) => {
        const s = toScreen(a);
        const e = toScreen(b);
        return <line key={i} x1={s.x} y1={s.y} x2={e.x} y2={e.y} style={LINE} />;
      })}
      <g transform={`translate(${(at.x + 10).toFixed(1)} ${(at.y + 10).toFixed(1)})`}>
        <rect width={text.length * 6.2 + 12} height={18} rx={4} style={{ fill: 'var(--k1-snap)' }} />
        <text x={6} y={13} style={{ fill: '#fff', fontSize: 11, fontFamily: 'var(--font)' }}>
          {text}
        </text>
      </g>
    </g>
  );
});
