// Phones get their own arrangement of the panels (D-121); tablets keep the desktop layout with
// large touch targets. "Phone" follows the screen, not the window, on touch devices: the on-screen
// keyboard makes the window short and wide without turning the phone.

import { useApp } from './context';
import type { AppStore, UiStyle } from '../store/store';

export type PhoneLayout = 'portrait' | 'landscape' | null;

const matches = (query: string): boolean => typeof window !== 'undefined' && typeof window.matchMedia === 'function' && window.matchMedia(query).matches;

/** A finger is the main pointer (phones, tablets), also when Android names an attached mouse or pen as the main one. */
export const coarsePointer = (): boolean => matches('(pointer: coarse)') || /Android|iPhone|iPad/.test(navigator.userAgent);

/** False on touch screens without a mouse: no tooltips. */
export const canHover = (): boolean => !matches('(hover: none)');

export function phoneLayout(): PhoneLayout {
  if (typeof window === 'undefined') return null;
  const { screen, innerWidth } = window;
  if (coarsePointer() && Math.min(screen?.width || Infinity, screen?.height || Infinity) < 600) {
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
    // the keyboard opened: keep the field being typed in above it
    if (phone && document.activeElement?.matches('input, textarea')) document.activeElement.scrollIntoView({ block: 'center' });
  };
  update();
  window.addEventListener('resize', update);
  window.screen?.orientation?.addEventListener?.('change', update);
  return () => {
    window.removeEventListener('resize', update);
    window.screen?.orientation?.removeEventListener?.('change', update);
  };
}

/** The interface style on screen: phones always use the guided one (labelled tool groups, 44 px targets). */
export const useUiStyle = (): UiStyle => useApp((s) => (s.phone ? 'guided' : s.uiStyle));
