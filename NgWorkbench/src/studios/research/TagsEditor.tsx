import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type { Tag } from '../../core-api/types';
import { dedupeTagNames, parseTagsInput, validateTagName } from './research-format';

interface TagsEditorProps {
  entityType: string;
  entityId: string;
}

/// Tag chips + add/remove for one note or source (Stage C R3). Tags persist
/// in the `tag`/`tagging` tables; the note/source file is never touched.
export function TagsEditor({ entityType, entityId }: TagsEditorProps) {
  const [tags, setTags] = useState<Tag[]>([]);
  const [input, setInput] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [reloadKey, setReloadKey] = useState(0);

  useEffect(() => {
    let cancelled = false;
    command<Tag[]>('list_entity_tags', { entityType, entityId })
      .then((loaded) => {
        if (!cancelled) setTags(loaded);
      })
      .catch((e: unknown) => {
        if (!cancelled) setError(errorMessage(e));
      });
    return () => {
      cancelled = true;
    };
  }, [entityType, entityId, reloadKey]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    onEvent<null>(WORKSPACE_CHANGED_EVENT, () => setReloadKey((k) => k + 1))
      .then((off) => {
        unlisten = off;
      })
      .catch(() => undefined);
    return () => unlisten?.();
  }, []);

  const apply = useCallback(
    async (nextNames: string[]) => {
      setError(null);
      try {
        const updated = await command<Tag[]>('set_entity_tags', {
          entityType,
          entityId,
          tags: nextNames,
        });
        setTags(updated);
      } catch (e) {
        setError(errorMessage(e));
      }
    },
    [entityType, entityId],
  );

  const addFromInput = () => {
    const parsed = parseTagsInput(input);
    if (parsed.length === 0) return;
    for (const name of parsed) {
      const problem = validateTagName(name);
      if (problem !== null) {
        setError(problem);
        return;
      }
    }
    void apply(dedupeTagNames([...tags.map((t) => t.name), ...parsed]));
    setInput('');
  };

  return (
    <section className="research__tags" aria-label="Tags">
      <h3 className="research__section-title">Tags</h3>
      {tags.length === 0 ? (
        <p className="studio__placeholder">No tags yet.</p>
      ) : (
        <ul className="research__tag-list">
          {tags.map((tag) => (
            <li key={tag.id} className="research__tag-chip">
              <span>{tag.name}</span>
              <button
                type="button"
                aria-label={`Remove tag ${tag.name}`}
                onClick={() => void apply(tags.filter((t) => t.id !== tag.id).map((t) => t.name))}
              >
                ×
              </button>
            </li>
          ))}
        </ul>
      )}
      <div className="research__tag-add">
        <input
          aria-label="New tag names, comma separated"
          placeholder="tag, another-tag"
          value={input}
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              addFromInput();
            }
          }}
        />
        <button type="button" onClick={addFromInput} disabled={input.trim() === ''}>
          Add tag
        </button>
      </div>
      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}
    </section>
  );
}
