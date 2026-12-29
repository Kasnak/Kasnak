// IO-10 paste an image from the clipboard (Ctrl+V with image data, e.g. a screenshot or an image
// copied in a browser) → the same choice as dropping an image file: "Use as tracing image" or
// "Image to embroidery" (desktop). Kasnak objects on the clipboard always win.

import { CLIPBOARD_PREFIX } from '../lib/clipboard';
import type { Controller } from '../store/controller';
import { openAutoDigitize } from '../components/panels/AutoDigitizePanel';

const IMAGE_TYPES = ['image/png', 'image/jpeg', 'image/webp', 'image/bmp', 'image/gif'];

const extOf = (mime: string) => (mime === 'image/jpeg' ? 'jpg' : mime.split('/')[1] || 'png');

/** Offer a pasted image like a dropped one. Returns false when the image cannot be used here. */
export function offerImage(c: Controller, bytes: Uint8Array, mime: string): boolean {
  const name = `${c.t('arr.paste.imageName')}.${extOf(mime)}`;
  if (c.backdropSupported) {
    c.openDialog({ kind: 'imageDrop', name, bytes });
    return true;
  }
  if (c.engine.features.autoDigitize) {
    openAutoDigitize(c, { name, bytes }); // ui-fn (arrange/digitize): the function panel
    return true;
  }
  c.toast('info', c.t('digitize.desktopOnly'));
  return false;
}

/** The image of a paste event, unless the clipboard also holds Kasnak objects. */
export function imageFromPaste(data: DataTransfer | null): File | null {
  if (!data) return null;
  if ((data.getData('text/plain') ?? '').startsWith(CLIPBOARD_PREFIX)) return null;
  for (const item of Array.from(data.items ?? [])) {
    if (item.kind === 'file' && IMAGE_TYPES.includes(item.type)) {
      const f = item.getAsFile();
      if (f) return f;
    }
  }
  for (const f of Array.from(data.files ?? [])) if (IMAGE_TYPES.includes(f.type)) return f;
  return null;
}

/**
 * Window capture-phase paste listener: an image paste is handled here (and the armed paste of the
 * app clipboard dropped); anything else continues to the app's own paste handling.
 */
export function installImagePaste(c: Controller): () => void {
  const onPaste = (e: ClipboardEvent) => {
    const target = e.target as HTMLElement | null;
    const typing = !!target && (target.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName));
    if (typing || c.store.getState().dialog) return;
    const file = imageFromPaste(e.clipboardData);
    if (!file) return;
    e.preventDefault();
    e.stopPropagation();
    c.disarmPaste();
    void file.arrayBuffer().then((buf) => offerImage(c, new Uint8Array(buf), file.type));
  };
  window.addEventListener('paste', onPaste, true);
  return () => window.removeEventListener('paste', onPaste, true);
}

const cannotRead = (c: Controller) => c.toast('info', c.t(c.store.getState().hasKeyboard ? 'arr.paste.useKeyboard' : 'arr.paste.useKeyboard_touch'));

/** Menu / palette "Paste image": read an image with the async clipboard API (where allowed). */
export async function pasteImageFromClipboard(c: Controller): Promise<boolean> {
  const cb = (globalThis.navigator as Navigator | undefined)?.clipboard as (Clipboard & { read?: () => Promise<ClipboardItems> }) | undefined;
  if (!cb || typeof cb.read !== 'function') {
    cannotRead(c);
    return false;
  }
  try {
    for (const item of await cb.read()) {
      const type = item.types.find((t) => IMAGE_TYPES.includes(t));
      if (!type) continue;
      const blob = await item.getType(type);
      return offerImage(c, new Uint8Array(await blob.arrayBuffer()), type);
    }
    c.toast('info', c.t('arr.paste.noImage'));
  } catch {
    cannotRead(c);
  }
  return false;
}
