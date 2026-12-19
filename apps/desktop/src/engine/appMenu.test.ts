import { describe, expect, it } from 'vitest';
import { accelerator } from './appMenu';

describe('menu bar shortcuts', () => {
  it('turns registry combos with ⌘ or a function key into menu accelerators', () => {
    expect(accelerator('mod+s')).toBe('CmdOrCtrl+S');
    expect(accelerator('mod+shift+z')).toBe('CmdOrCtrl+Shift+Z');
    expect(accelerator('mod+alt+1')).toBe('CmdOrCtrl+Alt+1');
    expect(accelerator('mod+arrowleft')).toBe('CmdOrCtrl+ArrowLeft');
    expect(accelerator('f1')).toBe('F1');
  });

  it('leaves out keys that would be taken from text fields or that it cannot name', () => {
    expect(accelerator('v')).toBeUndefined();
    expect(accelerator('delete')).toBeUndefined();
    expect(accelerator('shift+a')).toBeUndefined();
    expect(accelerator('+')).toBeUndefined();
    expect(accelerator('mod++')).toBeUndefined();
    expect(accelerator('mod+§')).toBeUndefined();
    // Punctuation is named by its place on the keyboard: ⌘, would show as ⌘Ö on a Turkish one.
    expect(accelerator('mod+,')).toBeUndefined();
    expect(accelerator('mod+=')).toBeUndefined();
    expect(accelerator(undefined)).toBeUndefined();
  });
});
