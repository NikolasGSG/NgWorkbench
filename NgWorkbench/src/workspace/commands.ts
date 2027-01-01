/// Shell-neutral owner command registry (E6, C3, §6.1). The active editor
/// registers palette commands under one owner name; the shell lists them in
/// the command palette. Pure data helpers: no React, no IPC.

/// One command shown in the shell command palette.
export interface WorkspaceCommand {
  id: string;
  label: string;
  hint: string;
  keys?: string;
  run: () => void;
}

/// Commands registered by one owner (for example the active editor host).
export interface OwnerCommandSet {
  owner: string;
  commands: WorkspaceCommand[];
}

/// Replace one owner's commands; an empty list removes the owner.
export function setOwnerCommands(
  current: readonly OwnerCommandSet[],
  owner: string,
  commands: readonly WorkspaceCommand[],
): OwnerCommandSet[] {
  const next = current.filter((entry) => entry.owner !== owner);
  if (commands.length > 0) next.push({ owner, commands: [...commands] });
  return next;
}

/// Remove one owner's commands; other owners keep theirs.
export function clearOwnerCommands(
  current: readonly OwnerCommandSet[],
  owner: string,
): OwnerCommandSet[] {
  return current.filter((entry) => entry.owner !== owner);
}

/// Flatten all registered commands in registration order.
export function listWorkspaceCommands(current: readonly OwnerCommandSet[]): WorkspaceCommand[] {
  return current.flatMap((entry) => entry.commands);
}
