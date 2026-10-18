// The ui-production (K3) dialogs, rendered by DialogHost for `dialog: { kind: 'production', view }`.

import type { ProductionView } from './state';
import { ChartsDialog } from './ChartsDialog';
import { ExportHistoryDialog } from './ExportHistoryDialog';
import { NeedleMapDialog } from './NeedleMapDialog';
import { ReportDialog } from './ReportDialog';
import { ShoppingListDialog } from './ShoppingListDialog';
import { VectorExportDialog } from './VectorExportDialog';

export function ProductionDialog({ view, onClose }: { view: ProductionView; onClose: () => void }) {
  switch (view.id) {
    case 'report':
      return <ReportDialog initialKind={view.kind} onClose={onClose} />;
    case 'vector':
      return <VectorExportDialog initialContent={view.content} onClose={onClose} />;
    case 'charts':
      return <ChartsDialog initialTab={view.tab} onClose={onClose} />;
    case 'needles':
      return <NeedleMapDialog onClose={onClose} />;
    case 'shopping':
      return <ShoppingListDialog onClose={onClose} />;
    case 'history':
      return <ExportHistoryDialog onClose={onClose} />;
  }
}
