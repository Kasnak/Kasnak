// Phones get their own arrangement of the panels (D-121); tablets keep the desktop layout with
// large touch targets. "Phone" follows the screen, not the window, on touch devices: the on-screen
// keyboard makes the window short and wide without turning the phone.

import { useApp } from './context';
import type { AppStore, UiStyle } from '../store/store';

export type PhoneLayout = 'portrait' | 'landscape' | null;

const matches = (query: string): boolean => typeof window !== 'undefined' && typeof window.matchMedia === 'function' && window.matchMedia(query).matches;

/** A finger is the main pointer (phones, tablets), also when Android names an attached mouse or pen as the main one: styles ask for `data-k-finger` on the root, not for `(pointer: coarse)`. */
export const coarsePointer = (): boolean => matches('(pointer: coarse)') || /Android|iPhone|iPad/.test(navigator.userAgent);

/** Is this a field the on-screen keyboard writes into? */
export const isTextField = (el: Element | null): el is HTMLElement =>
  !!el?.matches('textarea, [contenteditable="true"], input:not([type="checkbox"], [type="radio"], [type="range"], [type="color"], [type="file"], [type="button"])');

/** For a list with a search field (`onOpenAutoFocus`): on touch screens it opens without the keyboard, which would cover the list. */
export function openWithoutKeyboard(e: Event): void {
  if (!coarsePointer()) return;
  e.preventDefault();
  (e.currentTarget as HTMLElement).focus();
}

/** False on touch screens without a mouse: no tooltips. */
export const canHover = (): boolean => !matches('(hover: none)');

export function phoneLayout(): PhoneLayout {
  if (typeof window === 'undefined') return null;
  const { screen, innerWidth } = window;
  if (coarsePointer() && Math.min(screen?.width || Infinity, screen?.height || Infinity) < 600) {
    // An iPhone always says portrait here, and turned while typing its window can be wide and short; it has no windows
    // side by side, so the width tells.
    if (/iPhone/.test(navigator.userAgent)) return innerWidth > Math.min(screen.width, screen.height) ? 'landscape' : 'portrait';
    const type = screen.orientation?.type;
    return (type ? type.startsWith('landscape') : matches('(orientation: landscape)')) ? 'landscape' : 'portrait';
  }
  return innerWidth > 0 && innerWidth <= 760 ? 'portrait' : null;
}

/** Keep `phone` in step with rotation and window size. Returns the unsubscribe function. */
export function watchPhone(store: AppStore): () => void {
  const update = () => {
    const phone = phoneLayout();
    if (store.getState().phone !== phone) store.setState({ phone });
  };
  update();
  window.addEventListener('resize', update);
  window.screen?.orientation?.addEventListener?.('change', update);
  return () => {
    window.removeEventListener('resize', update);
    window.screen?.orientation?.removeEventListener?.('change', update);
  };
}

/** How tall the window is without a keyboard when it was never seen that way: the phone was turned while typing. */
function screenHeight(): number {
  const { width = 0, height = 0 } = window.screen ?? {};
  const [short, long] = width < height ? [width, height] : [height, width];
  const [w, h] = window.innerWidth > short ? [long, short] : [short, long];
  return coarsePointer() && w - window.innerWidth < 100 ? h : 0; // else a window beside another app
}

/**
 * The on-screen keyboard: `data-k-keyboard` on the root while it is open, and in `--k-keyboard` the height it
 * covers (iOS; Android makes the window shorter instead). It follows the window, not the focus: bars that came
 * back the moment a field loses the focus moved other buttons under the finger that was still tapping.
 * `onScreen` is told when it covers the page: then nobody types on a real keyboard, whatever iOS says is connected.
 */
export function watchKeyboard(onScreen?: () => void): () => void {
  const root = document.documentElement;
  const view = window.visualViewport;
  const tallest = new Map<number, number>(); // by window width: upright and sideways
  let width = window.innerWidth;
  let turned = false;
  const update = () => {
    const bottom = view ? Math.round(view.offsetTop + view.height) : window.innerHeight;
    const covered = view && view.scale === 1 ? Math.max(0, window.innerHeight - bottom) : 0;
    const height = Math.min(window.innerHeight, view ? view.height * view.scale : Infinity);
    const full = Math.max(height, tallest.get(window.innerWidth) ?? screenHeight());
    tallest.set(window.innerWidth, full);
    const open = full - height > 100 && (isTextField(document.activeElement) || 'kKeyboard' in root.dataset);
    if (open) root.dataset.kKeyboard = '';
    else delete root.dataset.kKeyboard;
    root.style.setProperty('--k-keyboard', `${open ? covered : 0}px`);
    if (window.innerWidth !== width) turned = true;
    width = window.innerWidth;
    if (open && turned) {
      turned = false;
      setTimeout(() => document.activeElement?.scrollIntoView?.({ block: 'center' }), 300); // once the panels have moved
    }
    if (!open || !view || window.innerHeight - view.height < 100) return;
    onScreen?.();
    // iOS pushed the page up for the field, but everything now ends above the keyboard: back in place, field in view
    const field = document.activeElement;
    if (view.offsetTop > 0) {
      window.scrollTo(0, 0);
      field?.scrollIntoView?.({ block: 'nearest' });
    }
  };
  // A window that stays small without a text field is a small window (split screen), not a keyboard.
  let timer: ReturnType<typeof setTimeout> | undefined;
  const left = () => {
    clearTimeout(timer);
    timer = setTimeout(() => {
      if (!isTextField(document.activeElement)) delete root.dataset.kKeyboard;
      update();
    }, 600);
  };
  window.addEventListener('resize', update);
  view?.addEventListener('resize', update);
  view?.addEventListener('scroll', update);
  document.addEventListener('focusout', left);
  update();
  return () => {
    clearTimeout(timer);
    window.removeEventListener('resize', update);
    view?.removeEventListener('resize', update);
    view?.removeEventListener('scroll', update);
    document.removeEventListener('focusout', left);
    delete root.dataset.kKeyboard;
    root.style.removeProperty('--k-keyboard');
  };
}

/** The interface style on screen: phones always use the guided one (labelled tool groups, 44 px targets). */
export const useUiStyle = (): UiStyle => useApp((s) => (s.phone ? 'guided' : s.uiStyle));
