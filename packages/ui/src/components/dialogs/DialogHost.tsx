// Renders the active dialog from the store.

import { useApp, useController } from '../../app/context';
import { AiConsentDialog, AiProvidersDialog } from '../ai/AiDialogs';
import { AutoDigitizeDialog } from './AutoDigitizeDialog';
import { CommandPalette } from './CommandPalette';
import { ExportDialog } from './ExportDialog';
import { ExportPngDialog } from './ExportPngDialog';
import { RecoveryDialog, SettingsDialog, ShortcutsDialog, UnsavedDialog } from './SimpleDialogs';
import { SvgImportDialog } from './SvgImportDialog';
import { WelcomeDialog } from './WelcomeDialog';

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
      return <RecoveryDialog info={dialog.info} />;
    case 'welcome':
      return <WelcomeDialog startAt={dialog.startAt} />;
    case 'commandPalette':
      return <CommandPalette onClose={close} />;
    case 'shortcuts':
      return <ShortcutsDialog onClose={close} />;
  }
}
