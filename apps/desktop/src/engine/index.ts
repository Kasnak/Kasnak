// Desktop (Tauri) adapter for @kasnak/engine-api.
export { createDesktopEngine, DESKTOP_FEATURES } from './engine';
export { createDesktopHost } from './host';
export { createDesktopAi } from './ai';
export { DesktopIpcError } from './ipc';
export { decodeFrame, decodePattern, toArrayBuffer } from './frame';
