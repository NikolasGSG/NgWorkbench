import { describe, it, expect } from 'vitest';
import { resolveShortcut, type ShortcutInput } from './shortcuts';

const base: ShortcutInput = {
  key: 'k',
  metaKey: true,
  shiftKey: false,
  altKey: false,
  inTextField: false,
};

describe('resolveShortcut (O-02.2 minimal Cmd set)', () => {
  it('Cmd+K toggles the command palette, even in a text field', () => {
    expect(resolveShortcut(base, 6)).toEqual({ type: 'palette' });
    expect(resolveShortcut({ ...base, inTextField: true }, 6)).toEqual({ type: 'palette' });
  });

  it('Cmd+1..6 select studios by index', () => {
    expect(resolveShortcut({ ...base, key: '1' }, 6)).toEqual({ type: 'studio', index: 0 });
    expect(resolveShortcut({ ...base, key: '6' }, 6)).toEqual({ type: 'studio', index: 5 });
  });

  it('digits beyond the studio count are ignored', () => {
    expect(resolveShortcut({ ...base, key: '7' }, 6)).toBeNull();
    expect(resolveShortcut({ ...base, key: '0' }, 6)).toBeNull();
  });

  it('Cmd+W closes a tab and Cmd+\\ toggles the inspector', () => {
    expect(resolveShortcut({ ...base, key: 'w' }, 6)).toEqual({ type: 'close-tab' });
    expect(resolveShortcut({ ...base, key: '\\' }, 6)).toEqual({ type: 'toggle-inspector' });
  });

  it('Cmd+Shift+N opens a new window', () => {
    expect(resolveShortcut({ ...base, key: 'N', shiftKey: true }, 6)).toEqual({
      type: 'new-window',
    });
    expect(resolveShortcut({ ...base, key: 'n' }, 6)).toBeNull();
  });

  it('non-palette shortcuts yield to text fields', () => {
    expect(resolveShortcut({ ...base, key: 'w', inTextField: true }, 6)).toBeNull();
    expect(resolveShortcut({ ...base, key: '1', inTextField: true }, 6)).toBeNull();
    expect(resolveShortcut({ ...base, key: '\\', inTextField: true }, 6)).toBeNull();
  });

  it('ignores shortcuts without meta, with alt, or shifted digits', () => {
    expect(resolveShortcut({ ...base, metaKey: false }, 6)).toBeNull();
    expect(resolveShortcut({ ...base, altKey: true }, 6)).toBeNull();
    expect(resolveShortcut({ ...base, key: '!', shiftKey: true }, 6)).toBeNull();
  });
});
