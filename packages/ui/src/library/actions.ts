// Registry actions of the ui-library (K3) features (registered in app/actions.ts): menus, the
// command palette, custom shortcuts and the quick strip all see them. Library / USB actions are
// hidden when the host lacks them (web).

import { ArchiveRestore, Archive, BookmarkPlus, FileInput, LayoutTemplate, LibraryBig, Share2, Usb, FolderOpen } from 'lucide-react';
import type { Action } from '../app/actions';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { libraryApi } from './state';
import { toggleLibrary } from './ops';
import { editImportOptions } from './importOptions';
import { quickSaveToUsb, shareDesign, shareMode, usbSupported } from './usb';
import { exportBackup, pickRestore } from './backup';
import { loadTemplates } from './templates';

const hasObjects = (s: AppState) => (s.design?.objects.length ?? 0) > 0;

export function createLibraryActions(c: Controller): Action[] {
  const share = shareMode(c);
  return [
    {
      id: 'view.library',
      group: 'view',
      label: 'library.actions.library',
      icon: LibraryBig,
      keys: ['mod+shift+l'],
      available: !!libraryApi(c),
      run: () => toggleLibrary(c),
    },
    {
      id: 'file.saveAsTemplate',
      group: 'file',
      label: 'library.actions.saveAsTemplate',
      icon: BookmarkPlus,
      enabled: hasObjects,
      run: () => {
        void loadTemplates(c);
        c.openDialog({ kind: 'library', dialog: { type: 'template' } });
      },
    },
    {
      id: 'file.newFromTemplate',
      group: 'file',
      label: 'library.actions.newFromTemplate',
      icon: LayoutTemplate,
      run: () => {
        void loadTemplates(c);
        c.openDialog({ kind: 'welcome', startAt: 'templates' });
      },
    },
    {
      id: 'file.importOptions',
      group: 'file',
      label: 'library.actions.importOptions',
      icon: FileInput,
      run: () => editImportOptions(c),
    },
    {
      id: 'file.saveToUsb',
      group: 'file',
      label: 'library.actions.saveToUsb',
      icon: Usb,
      keys: ['mod+alt+s'],
      available: usbSupported(c),
      enabled: hasObjects,
      run: () => void quickSaveToUsb(c),
    },
    {
      id: 'file.saveToUsbAs',
      group: 'file',
      label: 'library.actions.saveToUsbAs',
      icon: Usb,
      available: usbSupported(c),
      enabled: hasObjects,
      run: () => c.openDialog({ kind: 'library', dialog: { type: 'usb' } }),
    },
    {
      id: 'file.share',
      group: 'file',
      label: share === 'reveal' ? 'library.actions.showInFolder' : 'library.actions.share',
      icon: share === 'reveal' ? FolderOpen : Share2,
      available: share !== null,
      // desktop, not saved yet: the command explains (and offers Save) instead of being greyed out
      enabled: hasObjects,
      run: () => void shareDesign(c),
    },
    {
      id: 'file.backupLibrary',
      group: 'file',
      label: 'library.actions.backup',
      icon: Archive,
      run: () => void exportBackup(c),
    },
    {
      id: 'file.restoreLibrary',
      group: 'file',
      label: 'library.actions.restore',
      icon: ArchiveRestore,
      run: () => void pickRestore(c),
    },
  ];
}
