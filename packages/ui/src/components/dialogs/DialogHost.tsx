// Renders the active dialog from the store.

import { useApp, useController } from '../../app/context';
import { AiConsentDialog, AiProvidersDialog } from '../ai/AiDialogs';
import { AutoDigitizeDialog } from './AutoDigitizeDialog';
import { CommandPalette } from './CommandPalette';
import { ExportDialog } from './ExportDialog';
import { EmbDialog } from './EmbDialog';
import { ImageDropDialog } from './ImageDropDialog';
import { ProductPreview } from '../preview/ProductPreview';
import { ExportPngDialog } from './ExportPngDialog';
import { RecoveryDialog, SettingsDialog, ShortcutsDialog, UnsavedDialog } from './SimpleDialogs';
import { SvgImportDialog } from './SvgImportDialog';
import { WelcomeDialog } from './WelcomeDialog';
// ui-production (K3): reports, vector export, charts, needle map, shopping list, recent exports
import { ProductionDialog } from '../../production/ProductionDialogs';
// ui-lettering (K4)
import { LetteringDialog } from '../../lettering/LetteringDialogs';

export function DialogHost() {
  const c = useController();
  const dialog = useApp((s) => s.dialog);
  if (!dialog) return null;
  const close = () => c.closeDialog();
  switch (dialog.kind) {
    case 'export':
      return <ExportDialog onClose={close} />;
    case 'exportPng':
      return <ExportPngDialog onClose={close} />;
    case 'autoDigitize':
      return <AutoDigitizeDialog onClose={close} />;
    case 'svgImport':
      return <SvgImportDialog name={dialog.name} text={dialog.text} replace={dialog.replace} onClose={close} />;
    case 'settings':
      return <SettingsDialog onClose={close} section={dialog.section} />;
    case 'aiProviders':
      return <AiProvidersDialog editId={dialog.editId} onClose={close} />;
    case 'aiConsent':
      return <AiConsentDialog provider={dialog.provider} resolve={dialog.resolve} />;
    case 'unsaved':
      return <UnsavedDialog resolve={dialog.resolve} />;
    case 'recovery':
      return <RecoveryDialog info={dialog.info} items={dialog.items} />;
    case 'welcome':
      return <WelcomeDialog startAt={dialog.startAt} />;
    case 'commandPalette':
      return <CommandPalette onClose={close} />;
    case 'shortcuts':
      return <ShortcutsDialog onClose={close} edit={dialog.edit} />;
    case 'emb':
      return <EmbDialog name={dialog.name} info={dialog.info} onClose={close} />;
    case 'productPreview':
      return <ProductPreview onClose={close} />;
    case 'imageDrop':
      return <ImageDropDialog name={dialog.name} bytes={dialog.bytes} onClose={close} />;
    case 'production':
      return <ProductionDialog view={dialog.view} onClose={close} />;
    // ui-lettering (K4): name list (LT-22), make embroidery font (LT-04)
    case 'lettering':
      return <LetteringDialog view={dialog.view} onClose={close} />;
  }
}
