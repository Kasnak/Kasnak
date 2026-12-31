// Android's Back (D-121): closes what lies on top, as Escape does on a computer; with nothing open it leaves the app.

import type { Controller } from '../store/controller';
import { isTextField } from './device';

/** True when there was something to close. */
export function goBack(c: Controller): boolean {
  const find = (selector: string) => document.querySelector(selector);
  // A finger leaves the focus anywhere, so Escape starts at what is open. Menus and windows before the panel under them.
  const open = find('[data-radix-popper-content-wrapper], [role="dialog"][data-state="open"]') ?? find('.k-fn-panel:not([hidden])');
  const s = c.store.getState();
  if (!open && s.phone && (!s.propsCollapsed || s.sequenceOpen)) {
    c.store.setState({ propsCollapsed: true, sequenceOpen: false });
    return true;
  }
  // a field keeps Escape for what is typed in it: leave it first
  const field = document.activeElement;
  if (isTextField(field)) {
    field.blur();
    if (!open) return true;
  }
  return !(open ?? find('.k-lib-pane') ?? document.body).dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
}

/** MainActivity.kt sends `kasnak-back` and leaves the app unless it is answered. */
export function watchBack(c: Controller): () => void {
  const onBack = (e: Event) => {
    if (goBack(c)) e.preventDefault();
  };
  window.addEventListener('kasnak-back', onBack);
  return () => window.removeEventListener('kasnak-back', onBack);
}
