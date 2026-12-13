// Tool system. A tool is a small state machine fed with canvas pointer/keyboard events by
// <CanvasView/>. Tools never render: they publish transient feedback through the store
// (`toolPreview`, `dragTransform`, `dragAngle`) and commit through the controller.

import type { Point } from '@kasnak/engine-api';
import type { TFunction } from 'i18next';
import type { Controller } from '../store/controller';
import type { AppState, AppStore, ToolId } from '../store/store';

export interface CanvasPointer {
  /** World position (mm). */
  world: Point;
  /** Position in CSS px relative to the canvas. */
  screen: Point;
  button: number;
  buttons: number;
  shift: boolean;
  alt: boolean;
  /** Ctrl or Cmd. */
  mod: boolean;
}

export interface ToolContext {
  controller: Controller;
  store: AppStore;
  t: TFunction;
  state(): AppState;
  /** Convert screen pixels to mm at the current zoom. */
  px(n: number): number;
  /** Screen position of a world point. */
  toScreen(p: Point): Point;
}

export interface Tool {
  readonly id: ToolId;
  readonly cursor: string;
  down?(e: CanvasPointer): void;
  move?(e: CanvasPointer): void;
  up?(e: CanvasPointer): void;
  doubleClick?(e: CanvasPointer): void;
  /** Return true when the key was handled. */
  key?(e: KeyboardEvent): boolean;
  /** Abort the current gesture (Esc, tool switch). */
  cancel(): void;
  /** Called once when the tool becomes active (after the previous tool was disposed). */
  activate?(): void;
  /** The pointer left the canvas (hide a hover cursor). */
  leave?(): void;
  /** Called once when the tool is switched away from. */
  dispose?(): void;
  /** i18n key of the hint shown in the tool hint bar. */
  hint(): string;
  /** Extra canvas context-menu entries while this tool is active (shown first). */
  menu?(): ToolMenuItem[];
}

export interface ToolMenuItem {
  id: string;
  /** i18n key. */
  label: string;
  /** Combo shown at the right (formatCombo style, e.g. 'delete', 'mod+a'). */
  shortcut?: string;
  enabled: boolean;
  run(): void;
}
