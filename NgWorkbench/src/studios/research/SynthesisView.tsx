import { useEffect, useMemo, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type {
  ArtifactLink,
  Decision,
  NoteContent,
  NoteInfo,
  ResearchSource,
  Task,
} from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';
import { extractHeadings, firstParagraphText } from './note-markdown';
import { buildSynthesisMarkdown, type SynthesisSection } from './research-format';

interface AnchorOption {
  type: string;
  id: string;
  label: string;
}

interface LoadedSection extends SynthesisSection {
  path: string;
}

const MAX_SECTIONS = 20;

/** Collect note ids linked (either direction) to an anchor, optionally 2-hop. */
async function collectLinkedNoteIds(
  anchorType: string,
  anchorId: string,
  twoHop: boolean,
): Promise<string[]> {
  const ids: string[] = [];
  const seen = new Set<string>();
  const pushNotes = (links: ArtifactLink[], fromType: string, fromId: string) => {
    for (const link of links) {
      const otherType = link.source_type === fromType && link.source_id === fromId
        ? link.target_type
        : link.source_type;
      const otherId = link.source_type === fromType && link.source_id === fromId
        ? link.target_id
        : link.source_id;
      if (otherType === 'note' && otherId !== anchorId && !seen.has(otherId)) {
        seen.add(otherId);
        ids.push(otherId);
      }
    }
  };
  const [out, back] = await Promise.all([
    command<ArtifactLink[]>('list_outgoing', { sourceId: anchorId, sourceType: anchorType }),
    command<ArtifactLink[]>('list_backlinks', { targetId: anchorId, targetType: anchorType }),
  ]);
  pushNotes([...out, ...back], anchorType, anchorId);
  if (anchorType === 'note' && !seen.has(anchorId)) seen.add(anchorId);
  if (twoHop) {
    const firstHop = [...ids];
    for (const noteId of firstHop) {
      const [o2, b2] = await Promise.all([
        command<ArtifactLink[]>('list_outgoing', { sourceId: noteId, sourceType: 'note' }).catch(() => []),
        command<ArtifactLink[]>('list_backlinks', { targetId: noteId, targetType: 'note' }).catch(() => []),
      ]);
      pushNotes([...o2, ...b2], 'note', noteId);
    }
  }
  return ids.slice(0, MAX_SECTIONS);
}

/// Synthesis view (U5): assemble a reading outline from the notes linked to
/// an anchor item, then optionally save it as a new Markdown note.
export function SynthesisView({ projectId }: { projectId: string }) {
  const { openArtifact } = useWorkspace();
  const [anchors, setAnchors] = useState<AnchorOption[]>([]);
  const [anchorKey, setAnchorKey] = useState('');
  const [twoHop, setTwoHop] = useState(false);
  const [sections, setSections] = useState<LoadedSection[]>([]);
  const [skipped, setSkipped] = useState(0);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [saveTitle, setSaveTitle] = useState('');

  useEffect(() => {
    let cancelled = false;
    void (async () => {
      try {
        const [notes, sources, tasks, decisions] = await Promise.all([
          command<NoteInfo[]>('list_note_infos', { projectId }),
          command<ResearchSource[]>('list_research_sources', { projectId }),
          command<Task[]>('list_tasks', { projectId }),
          command<Decision[]>('list_decisions', { projectId }),
        ]);
        if (cancelled) return;
        const options: AnchorOption[] = [
          ...notes.map((n) => ({ type: 'note', id: n.id, label: `Note: ${n.title}` })),
          ...sources.map((s) => ({ type: 'research_source', id: s.id, label: `Source: ${s.title}` })),
          ...tasks.map((t) => ({ type: 'task', id: t.id, label: `Task: ${t.title}` })),
          ...decisions.map((d) => ({ type: 'decision_log', id: d.id, label: `Decision: ${d.title}` })),
        ];
        setAnchors(options);
        setAnchorKey((current) =>
          options.some((o) => `${o.type}:${o.id}` === current) ? current : (options[0] ? `${options[0].type}:${options[0].id}` : ''),
        );
      } catch (e) {
        if (!cancelled) setError(errorMessage(e));
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [projectId]);

  const anchor = useMemo(
    () => anchors.find((a) => `${a.type}:${a.id}` === anchorKey) ?? null,
    [anchors, anchorKey],
  );

  const assemble = async () => {
    if (anchor === null) return;
    setLoading(true);
    setError(null);
    setNotice(null);
    try {
      const noteIds = await collectLinkedNoteIds(anchor.type, anchor.id, twoHop);
      const loaded: LoadedSection[] = [];
      let skippedCount = 0;
      for (const noteId of noteIds) {
        try {
          const content = await command<NoteContent>('read_note_content', { id: noteId });
          loaded.push({
            noteId,
            title: content.title,
            path: content.relative_path,
            headings: extractHeadings(content.content).map((h) => h.text),
            snippet: firstParagraphText(content.content).slice(0, 300),
          });
        } catch {
          skippedCount += 1;
        }
      }
      setSections(loaded);
      setSkipped(skippedCount);
      setSaveTitle(`Synthesis: ${anchor.label.replace(/^[^:]+: /, '')}`);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setLoading(false);
    }
  };

  const saveAsNote = () => {
    if (anchor === null) return;
    const title = saveTitle.trim();
    if (title === '') {
      setError('Give the synthesis note a title first.');
      return;
    }
    const content = buildSynthesisMarkdown(
      anchor.label.replace(/^[^:]+: /, ''),
      sections,
    );
    setError(null);
    void command<NoteInfo>('create_research_note_from_content', { projectId, title, content })
      .then((created) => {
        setNotice(`Created synthesis note ${created.relative_path}.`);
        void openArtifact({ entity_type: 'note', entity_id: created.id });
      })
      .catch((e: unknown) => setError(errorMessage(e)));
  };

  return (
    <section className="research__view" aria-label="Synthesis">
      <div className="research__filterbar">
        <label>
          Anchor item
          <select
            aria-label="Synthesis anchor"
            value={anchorKey}
            onChange={(e) => setAnchorKey(e.target.value)}
            disabled={anchors.length === 0}
          >
            {anchors.length === 0 ? <option value="">No anchors available</option> : null}
            {anchors.map((a) => (
              <option key={`${a.type}:${a.id}`} value={`${a.type}:${a.id}`}>
                {a.label}
              </option>
            ))}
          </select>
        </label>
        <label>
          <input
            type="checkbox"
            checked={twoHop}
            onChange={(e) => setTwoHop(e.target.checked)}
          />{' '}
          Include notes linked to linked notes (2 hops)
        </label>
        <button type="button" onClick={() => void assemble()} disabled={anchor === null || loading}>
          {loading ? 'Assembling…' : 'Assemble outline'}
        </button>
      </div>

      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}
      {notice !== null ? (
        <p role="status" className="research__notice">
          {notice}
        </p>
      ) : null}

      {sections.length === 0 && !loading ? (
        <p className="studio__placeholder">
          Pick an anchor and assemble. Linked notes appear here as a reading outline;
          {skipped > 0 ? ` ${skipped} unreadable note(s) were skipped.` : ''}
        </p>
      ) : (
        <>
          <p role="status" className="research__hint">
            {sections.length} linked note{sections.length === 1 ? '' : 's'}
            {skipped > 0 ? ` · ${skipped} skipped (missing or unreadable)` : ''}.
          </p>
          {sections.map((section) => (
            <article key={section.noteId} className="research__synthesis-section">
              <h3>
                <button
                  type="button"
                  className="research__title-btn"
                  onClick={() => void openArtifact({ entity_type: 'note', entity_id: section.noteId })}
                >
                  {section.title}
                </button>
              </h3>
              <p className="research__hint">{section.path}</p>
              {section.snippet !== '' ? <p>{section.snippet}</p> : null}
              {section.headings.length > 0 ? (
                <ul>
                  {section.headings.map((heading, idx) => (
                    <li key={idx}>{heading}</li>
                  ))}
                </ul>
              ) : null}
            </article>
          ))}
          <div className="research__form">
            <label>
              Synthesis note title
              <input
                aria-label="Synthesis note title"
                value={saveTitle}
                onChange={(e) => setSaveTitle(e.target.value)}
              />
            </label>
            <button type="button" onClick={saveAsNote} disabled={saveTitle.trim() === ''}>
              Save as synthesis note
            </button>
          </div>
        </>
      )}
    </section>
  );
}
