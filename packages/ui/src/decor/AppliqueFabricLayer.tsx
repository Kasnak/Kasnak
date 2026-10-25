// ui-decor (K5): appliqué fabric under the stitches (AP-07; D-60). In the realistic view every
// appliqué with a fabric (colour, or a photo / print tiled at 40 mm) is drawn as its placement
// shape in the canvas background, below the stitch layer, so the cover stitches frame the fabric
// like the sewn piece. The stitch renderer itself does not draw fabric pieces yet (request to the
// renderer team); this layer is the canvas part.

import { memo, useEffect, useMemo, useState } from 'react';
import type { KObject } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { flattenPath, transformPolyline } from '../lib/bezier';
import { IDENTITY_AFFINE } from '../lib/geometry';
import { fabricImageUrl, fabricOf } from './applique';

/** Size of one tile of a fabric photo (mm). */
const PHOTO_TILE_MM = 40;

function piecePath(o: KObject): string {
  if (o.shape.type !== 'path') return '';
  const lines = flattenPath(o.shape.path, 0.1).map((l) => transformPolyline(l, o.transform ?? IDENTITY_AFFINE));
  return lines
    .filter((l) => l.closed && l.points.length >= 3)
    .map((l) => `M${l.points.map((p) => `${p.x.toFixed(2)} ${p.y.toFixed(2)}`).join('L')}Z`)
    .join('');
}

export const AppliqueFabricLayer = memo(function AppliqueFabricLayer() {
  const c = useController();
  const realistic = useApp((s) => s.renderMode === 'realistic');
  const objects = useApp((s) => s.design?.objects);
  const view = useApp((s) => s.view);
  const viewport = useApp((s) => s.viewport);
  const pieces = useMemo(
    () =>
      (objects ?? [])
        .filter((o) => o.visible && !o.guide && o.stitch.type === 'applique' && fabricOf(o))
        .map((o) => ({ id: o.id, d: piecePath(o), fabric: fabricOf(o)! }))
        .filter((p) => p.d),
    [objects],
  );
  const images = useMemo(() => [...new Set(pieces.map((p) => p.fabric.image).filter((x): x is string => !!x))], [pieces]);
  const [urls, setUrls] = useState<Record<string, string>>({});
  useEffect(() => {
    let live = true;
    for (const a of images) if (!urls[a]) void fabricImageUrl(c, a).then((u) => live && u && setUrls((m) => ({ ...m, [a]: u })));
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [images, c]);
  if (!realistic || !pieces.length) return null;
  const { zoom } = view;
  const tx = viewport.width / 2 - view.centerX * zoom;
  const ty = viewport.height / 2 - view.centerY * zoom;
  return (
    <g className="k-decor-fabric-layer" transform={`matrix(${zoom} 0 0 ${zoom} ${tx} ${ty})`}>
      <defs>
        {images.map((a, i) =>
          urls[a] ? (
            <pattern key={a} id={`k-decor-fabric-${i}`} patternUnits="userSpaceOnUse" width={PHOTO_TILE_MM} height={PHOTO_TILE_MM}>
              <image href={urls[a]} width={PHOTO_TILE_MM} height={PHOTO_TILE_MM} preserveAspectRatio="xMidYMid slice" />
            </pattern>
          ) : null,
        )}
      </defs>
      {pieces.map((p) => {
        const img = p.fabric.image ? images.indexOf(p.fabric.image) : -1;
        const fill = img >= 0 && p.fabric.image && urls[p.fabric.image] ? `url(#k-decor-fabric-${img})` : (p.fabric.color ?? '#d9c7a7');
        return <path key={p.id} className="k-decor-fabric-piece" d={p.d} style={{ fill }} data-fabric={p.fabric.name || undefined} />;
      })}
    </g>
  );
});
