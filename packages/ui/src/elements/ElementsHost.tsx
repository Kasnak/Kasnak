// The ui-elements floating panel on show (frame, monogram designer, save / rename), mounted once
// by <KasnakApp/>. Closing it restores the design view (live previews are dropped).

import { useElements } from './state';
import { FramePanel } from './FramePanel';
import { MonogramPanel } from './MonogramPanel';
import { SavePanel } from './SavePanel';

export function ElementsHost() {
  const panel = useElements((s) => s.panel);
  if (!panel) return null;
  switch (panel.kind) {
    case 'frame':
      return <FramePanel frameId={panel.frameId} />;
    case 'monogram':
      return <MonogramPanel layout={panel.layout} />;
    case 'save':
      return <SavePanel key={panel.renameId ?? 'new'} renameId={panel.renameId} />;
  }
}
