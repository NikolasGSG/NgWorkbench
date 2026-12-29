import { useEffect, useMemo, useState } from 'react';
import { command } from '../core-api/client';
import type { Note, Project, Task } from '../core-api/types';
import { studios } from '../studios/manifest';
import { useWorkspace } from '../workspace/context';
import { tabKey } from '../workspace/state';
import { filterPaletteItems } from './palette';

interface PaletteAction {
  id: string;
  label: string;
  hint: string;
  run: () => void;
}

/// Cmd+K command entry (Phase 4 / O-02.2): jump to studios, open projects,
/// tasks, notes, and already-open tabs. Keyboard: arrows + Enter + Escape.
export function CommandPalette() {
  const {
    setPaletteOpen,
    setActiveStudio,
    setActiveProjectId,
    openArtifact,
    activateTab,
    tabs,
    tabTitles,
    activeProjectId,
  } = useWorkspace();
  const [query, setQuery] = useState('');
  const [selected, setSelected] = useState(0);
  const [projects, setProjects] = useState<Project[]>([]);
  const [tasks, setTasks] = useState<Task[]>([]);
  const [notes, setNotes] = useState<Note[]>([]);

  useEffect(() => {
    command<Project[]>('list_projects')
      .then(setProjects)
      .catch(() => setProjects([]));
    if (activeProjectId !== null) {
      command<Task[]>('list_tasks', { projectId: activeProjectId })
        .then(setTasks)
        .catch(() => setTasks([]));
      command<Note[]>('list_notes', { projectId: activeProjectId })
        .then(setNotes)
        .catch(() => setNotes([]));
    }
  }, [activeProjectId]);

  const actions = useMemo<PaletteAction[]>(() => {
    const list: PaletteAction[] = [];
    for (const studio of studios.list()) {
      list.push({
        id: `studio:${studio.id}`,
        label: `Go to ${studio.title}`,
        hint: 'Studio',
        run: () => setActiveStudio(studio.id),
      });
    }
    for (const project of projects) {
      list.push({
        id: `project:${project.id}`,
        label: `Open project ${project.name}`,
        hint: 'Project',
        run: () => {
          setActiveProjectId(project.id);
          void openArtifact({ entity_type: 'project', entity_id: project.id });
        },
      });
    }
    for (const task of tasks) {
      list.push({
        id: `task:${task.id}`,
        label: `Open task ${task.title}`,
        hint: 'Task',
        run: () => void openArtifact({ entity_type: 'task', entity_id: task.id }),
      });
    }
    for (const note of notes) {
      list.push({
        id: `note:${note.id}`,
        label: `Open note ${note.title}`,
        hint: 'Note',
        run: () => void openArtifact({ entity_type: 'note', entity_id: note.id }),
      });
    }
    for (const tab of tabs) {
      const title = tabTitles[tabKey(tab)] ?? `${tab.entity_type} ${tab.entity_id.slice(0, 8)}`;
      list.push({
        id: `tab:${tabKey(tab)}`,
        label: `Switch to tab ${title}`,
        hint: 'Open tab',
        run: () => activateTab(tab),
      });
    }
    return list;
  }, [projects, tasks, notes, tabs, tabTitles, setActiveStudio, setActiveProjectId, openArtifact, activateTab]);

  const filtered = useMemo(() => filterPaletteItems(actions, query), [actions, query]);

  useEffect(() => {
    setSelected(0);
  }, [query]);

  const run = (action: PaletteAction) => {
    action.run();
    setPaletteOpen(false);
  };

  return (
    <div
      className="overlay"
      role="presentation"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) setPaletteOpen(false);
      }}
    >
      <div className="palette" role="dialog" aria-modal="true" aria-label="Command entry">
        <input
          autoFocus
          aria-label="Command search"
          placeholder="Type a command or search…"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Escape') {
              e.preventDefault();
              setPaletteOpen(false);
            } else if (e.key === 'ArrowDown') {
              e.preventDefault();
              setSelected((s) => Math.min(s + 1, Math.max(filtered.length - 1, 0)));
            } else if (e.key === 'ArrowUp') {
              e.preventDefault();
              setSelected((s) => Math.max(s - 1, 0));
            } else if (e.key === 'Enter') {
              e.preventDefault();
              const action = filtered[selected];
              if (action) run(action);
            }
          }}
        />
        <ul className="palette__list">
          {filtered.map((action, index) => (
            <li key={action.id}>
              <button
                type="button"
                className={index === selected ? 'palette__item palette__item--selected' : 'palette__item'}
                aria-selected={index === selected}
                onMouseEnter={() => setSelected(index)}
                onClick={() => run(action)}
              >
                {action.label} <span className="artifact__hint">({action.hint})</span>
              </button>
            </li>
          ))}
          {filtered.length === 0 ? <li className="palette__empty">No matching commands.</li> : null}
        </ul>
      </div>
    </div>
  );
}
