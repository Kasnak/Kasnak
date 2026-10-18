// Types shared by the ui-library (K3) wiring in the shared files (store.ts, controller.ts) and the
// library module. Types only, so the shared files import nothing at runtime from here.

import type { EngineApi, ImportReport, MachineImportOptions } from '@kasnak/engine-api';
import type { BackupFile, RestorePlanItem } from './backup';

/** Dialogs of the library features, shown through `store.dialog = { kind: 'library', dialog }`. */
export type LibraryDialog =
  /** LB-03 batch conversion of library files. */
  | { type: 'convert'; paths: string[] }
  /**
   * IO-07 machine-file import options. 'ask' = first machine file (resolves the open), 'edit' = the
   * remembered options, 'reopen' = open the tab's file again with other options.
   */
  | {
      type: 'importOptions';
      mode: 'ask' | 'edit' | 'reopen';
      file?: { name: string; bytes: Uint8Array };
      resolve?: (options: MachineImportOptions | undefined | null) => void;
      engine?: EngineApi;
    }
  /** IO-02 PDF / AI artwork: the same options as SVG import. */
  | { type: 'vector'; name: string; bytes: Uint8Array; replace: boolean }
  /** MC-05 choose a USB stick (and remember it for the machine). */
  | { type: 'usb' }
  /** LB-11 save the design as a template. */
  | { type: 'template' }
  /** IO-07 what the import options changed in a machine file (warnings of a lenient read). */
  | { type: 'importReport'; name: string; report: ImportReport; chart: string | null }
  /** LB-09 restore a backup (preview of what is merged). */
  | { type: 'restore'; name: string; backup: BackupFile; plan: RestorePlanItem[] };

/** Calls the controller makes into the library module (set by `installLibrary`). */
export interface LibraryHooks {
  /**
   * Import options for machine file `name` (IO-07): the remembered ones, after asking the first
   * time. null = the user cancelled the open.
   */
  importOptions(name: string, bytes: Uint8Array): Promise<MachineImportOptions | undefined | null>;
  /**
   * A machine file was read into the document of `engine`: as the tab's document (`asTab`, the tab
   * then offers "Import options") or added to it (Import). Shows what the options changed.
   */
  opened(engine: EngineApi, name: string, bytes: Uint8Array, options: MachineImportOptions | undefined, asTab: boolean): void;
  /**
   * A file with an extension Kasnak does not open: when it is a known embroidery format, ask the
   * engine why (its message is shown as is) and return true; false = not handled.
   */
  explainUnsupported(name: string, bytes: Uint8Array): boolean;
  /** Vector artwork extensions the engine can import besides SVG (IO-02 / IO-03): pdf, ai, eps, dxf — or []. */
  vectorExts(): string[];
  /** Show the import options of a PDF / AI file (replace = open as a new document). */
  openVector(name: string, bytes: Uint8Array, replace: boolean): void;
}
