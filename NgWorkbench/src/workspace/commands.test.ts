import { describe, it, expect } from 'vitest';
import {
  clearOwnerCommands,
  listWorkspaceCommands,
  setOwnerCommands,
  type OwnerCommandSet,
  type WorkspaceCommand,
} from './commands';

function cmd(id: string, label = id): WorkspaceCommand {
  return { id, label, hint: 'Editor', run: () => undefined };
}

describe('workspace command registry (E6)', () => {
  it('adds one owner commands and lists them', () => {
    const next = setOwnerCommands([], 'editor', [cmd('save'), cmd('find')]);
    expect(next).toHaveLength(1);
    expect(listWorkspaceCommands(next).map((c) => c.id)).toEqual(['save', 'find']);
  });

  it('replaces an owner commands instead of duplicating them', () => {
    const first = setOwnerCommands([], 'editor', [cmd('save'), cmd('find')]);
    const second = setOwnerCommands(first, 'editor', [cmd('save')]);
    expect(second).toHaveLength(1);
    expect(listWorkspaceCommands(second).map((c) => c.id)).toEqual(['save']);
  });

  it('an empty list removes the owner', () => {
    const first = setOwnerCommands([], 'editor', [cmd('save')]);
    expect(setOwnerCommands(first, 'editor', [])).toEqual([]);
  });

  it('keeps other owners and removes only the requested owner', () => {
    let state: OwnerCommandSet[] = [];
    state = setOwnerCommands(state, 'editor', [cmd('editor.save')]);
    state = setOwnerCommands(state, 'other', [cmd('other.one')]);
    expect(listWorkspaceCommands(state).map((c) => c.id)).toEqual(['editor.save', 'other.one']);
    const cleared = clearOwnerCommands(state, 'editor');
    expect(cleared.map((entry) => entry.owner)).toEqual(['other']);
    expect(listWorkspaceCommands(cleared).map((c) => c.id)).toEqual(['other.one']);
  });

  it('copies the command list so later array changes do not leak in', () => {
    const commands = [cmd('save')];
    const next = setOwnerCommands([], 'editor', commands);
    commands.push(cmd('find'));
    expect(listWorkspaceCommands(next).map((c) => c.id)).toEqual(['save']);
  });
});
