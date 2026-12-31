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

/**
 * Called before something else takes the focus: Android keeps its bar with "Copy" over the app for what stays selected
 * in a field the finger has left. The text box keeps it for the list of characters beside it.
 */
export function unselectField(next: EventTarget | null): void {
  const field = document.activeElement as HTMLInputElement | null;
  if (!coarsePointer() || field === next || !field?.matches('input, textarea') || field.selectionStart === field.selectionEnd) return;
  if (field.matches('textarea') && field.closest('.k-field')?.contains(next as Node)) return;
  field.setSelectionRange(field.selectionEnd, field.selectionEnd);
}

const control = (el: Element): Element => el.closest('button, a, label, select, input, textarea, [role]') ?? el;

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
  let finger = false;
  let seen = 0;
  const update = () => {
    const bottom = view ? Math.round(view.offsetTop + view.height) : window.innerHeight;
    const covered = view && view.scale === 1 ? Math.max(0, window.innerHeight - bottom) : 0;
    const height = Math.min(window.innerHeight, view ? view.height * view.scale : Infinity);
    const full = Math.max(height, tallest.get(window.innerWidth) ?? screenHeight());
    tallest.set(window.innerWidth, full);
    const open = full - height > 100 && (isTextField(document.activeElement) || 'kKeyboard' in root.dataset);
    if (!open && finger && 'kKeyboard' in root.dataset) return; // a slow tap would press a button of the bars that come back
    if (open) root.dataset.kKeyboard = '';
    else delete root.dataset.kKeyboard;
    root.style.setProperty('--k-keyboard', `${open ? covered : 0}px`);
    if (window.innerWidth !== width) turned = true;
    width = window.innerWidth;
    if (open && (turned || height !== seen)) { // iOS leaves the field where it is when a window or a panel gets shorter
      const block = turned ? 'center' : 'nearest';
      turned = false;
      setTimeout(() => document.activeElement?.scrollIntoView?.({ block }), 300); // once the panels have moved
    }
    seen = height;
    if (open && view && view.offsetTop < 0) window.scrollTo(0, 0); // the number keys of iOS leave the cursor below its field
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
      if (finger) return left();
      if (!isTextField(document.activeElement)) delete root.dataset.kKeyboard;
      update();
    }, 600);
  };
  let lifted: ReturnType<typeof setTimeout> | undefined;
  const touch = (e: TouchEvent) => {
    finger = e.touches.length > 0;
    clearTimeout(lifted);
    // after the click; an iPhone can keep the end of a tap that closes the keyboard to itself, and no tap takes a second
    lifted = setTimeout(() => {
      finger = false;
      update();
    }, finger ? 1000 : 50);
  };
  // The page moves as the keyboard goes, and the tap would press the button that is under the finger by then.
  let under: Element | null = null; // what the finger touched that ends the typing
  let beside: Element[] = []; // and what lay within 20 px: a phone gives a near miss to the nearest button
  const down = (e: PointerEvent) => {
    under = e.pointerType === 'touch' && isTextField(document.activeElement) ? control(e.target as Element) : null;
    const at = (x: number, y: number) => document.elementFromPoint?.(e.clientX + x, e.clientY + y);
    beside = under ? [-20, 0, 20].flatMap((x) => [-20, 0, 20].map((y) => at(x, y))).filter((el) => !!el).map(control) : [];
  };
  const click = (e: MouseEvent) => {
    const touched = under;
    under = null; // a label sends a second click, to its field
    const pressed = control(e.target as Element);
    if (!touched?.isConnected || touched === pressed) return;
    const button = touched.matches('button, a');
    if (!button && beside.includes(pressed)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    if (button) (touched as HTMLElement).click(); // it moved away under the finger: Save of a comment
  };
  window.addEventListener('pointerdown', down, true); // at `touchstart` the canvas already has the focus
  window.addEventListener('click', click, true);
  const press = (e: MouseEvent) => unselectField(e.target);
  document.addEventListener('mousedown', press, true);
  const touches = ['touchstart', 'touchend', 'touchcancel'] as const;
  for (const t of touches) window.addEventListener(t, touch, { capture: true, passive: true });
  window.addEventListener('resize', update);
  view?.addEventListener('resize', update);
  view?.addEventListener('scroll', update);
  document.addEventListener('focusout', left);
  update();
  return () => {
    clearTimeout(timer);
    clearTimeout(lifted);
    window.removeEventListener('resize', update);
    view?.removeEventListener('resize', update);
    view?.removeEventListener('scroll', update);
    document.removeEventListener('focusout', left);
    document.removeEventListener('mousedown', press, true);
    window.removeEventListener('pointerdown', down, true);
    window.removeEventListener('click', click, true);
    for (const t of touches) window.removeEventListener(t, touch, { capture: true });
    delete root.dataset.kKeyboard;
    root.style.removeProperty('--k-keyboard');
  };
}

/** The interface style on screen: phones always use the guided one (labelled tool groups, 44 px targets). */
export const useUiStyle = (): UiStyle => useApp((s) => (s.phone ? 'guided' : s.uiStyle));
