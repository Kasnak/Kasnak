// Oval hoop (HO-03, D-44) for the canvas overlay: frame, dashed sewing field, stitches outside the
// field tinted red, centre cross. Drawn in design mm inside CanvasOverlay's world group (same
// classes as the rectangular hoop, so it looks the same in both themes).

import { memo, useMemo } from 'react';
import { useApp } from '../app/context';
import { decodeBuffer } from '../lib/stitchBuffer';
import { outOfOvalPath } from './hoop';

export const OvalHoop = memo(function OvalHoop({ hw, hh, fm }: { hw: number; hh: number; fm: number }) {
  const pattern = useApp((s) => s.previewPattern ?? s.pattern);
  const simulator = useApp((s) => s.simulator.open);
  const out = useMemo(() => (pattern ? outOfOvalPath(decodeBuffer(pattern.buffer), hw, hh) : ''), [pattern, hw, hh]);
  return (
    <>
      <ellipse className="k-hoop-frame" cx={0} cy={0} rx={hw + fm} ry={hh + fm} vectorEffect="non-scaling-stroke" />
      <ellipse className="k-hoop-outline" cx={0} cy={0} rx={hw} ry={hh} vectorEffect="non-scaling-stroke" />
      {out && !simulator && <path className="k-out-of-hoop" d={out} vectorEffect="non-scaling-stroke" />}
      <path className="k-hoop-center" d="M-3 0H3M0 -3V3" vectorEffect="non-scaling-stroke" />
    </>
  );
});
