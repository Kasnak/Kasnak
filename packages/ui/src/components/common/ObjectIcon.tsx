import { FileDown, Layers, MousePointerClick, PaintBucket, Route, Spline, Type, Waves } from 'lucide-react';
import type { KObject } from '@kasnak/engine-api';

/** Icon for an object by its shape / stitch type. */
export function ObjectIcon({ obj, size = 16 }: { obj: KObject; size?: number }) {
  if (obj.shape.type === 'text') return <Type size={size} aria-hidden />;
  if (obj.shape.type === 'stitches') return <FileDown size={size} aria-hidden />;
  switch (obj.stitch.type) {
    case 'fill':
      return <PaintBucket size={size} aria-hidden />;
    case 'satin':
      return <Route size={size} aria-hidden />;
    case 'contour':
      return <Waves size={size} aria-hidden />;
    case 'applique':
      return <Layers size={size} aria-hidden />;
    case 'manual':
      return <MousePointerClick size={size} aria-hidden />;
    case 'imported':
      return <FileDown size={size} aria-hidden />;
    default:
      return <Spline size={size} aria-hidden />;
  }
}
