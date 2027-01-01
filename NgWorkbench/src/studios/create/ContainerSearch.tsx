import { useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type { ContainerSearchHit, ContainerSearchResult } from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';
import { kindLabel } from './container-format';
import { splitSnippet } from './editor-search-location';

interface ContainerSearchProps {
  /// Active project id, or null to search every live project.
  scopeProjectId: string | null;
}

/// Create studio cross-container search section (E9, C14). Searches the
/// active project, or all live projects when no project is active, and opens
/// each result in its container tab at the chosen match.
export function ContainerSearch({ scopeProjectId }: ContainerSearchProps) {
  const { openArtifact } = useWorkspace();
  const [query, setQuery] = useState('');
  const [result, setResult] = useState<ContainerSearchResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [searching, setSearching] = useState(false);

  const runSearch = async () => {
    const trimmed = query.trim();
    setError(null);
    if (trimmed.length < 2) {
      setError('Type at least 2 characters to search.');
      setResult(null);
      return;
    }
    setSearching(true);
    try {
      const found = await command<ContainerSearchResult>('search_containers', {
        query: trimmed,
        projectId: scopeProjectId,
      });
      setResult(found);
    } catch (err: unknown) {
      setError(errorMessage(err));
      setResult(null);
    } finally {
      setSearching(false);
    }
  };

  const openMatch = (hit: ContainerSearchHit, matchIndex: number) => {
    if (result === null) return;
    void openArtifact(
      { entity_type: 'container', entity_id: hit.containerId },
      { jump: { query: result.query, matchIndex } },
    );
  };

  return (
    <div className="create-studio__section">
      <h3 className="create-studio__section-title">Search containers</h3>
      <form
        className="create-studio__search-row"
        onSubmit={(e) => {
          e.preventDefault();
          void runSearch();
        }}
      >
        <input
          className="create-studio__input create-studio__search-input"
          aria-label="Search all containers"
          placeholder="Search text in containers (minimum 2 characters)"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <button type="submit" className="create-studio__btn" disabled={searching || query.trim().length < 2}>
          {searching ? 'Searching…' : 'Search'}
        </button>
        {result !== null || error !== null ? (
          <button
            type="button"
            className="create-studio__btn create-studio__btn--small create-studio__btn--plain"
            onClick={() => {
              setQuery('');
              setResult(null);
              setError(null);
            }}
          >
            Clear
          </button>
        ) : null}
      </form>
      <p className="create-studio__hint">
        {scopeProjectId === null
          ? 'No active project: searching containers in all projects.'
          : 'Searching containers in the active project.'}{' '}
        Missing, binary, and files larger than 2 MiB are skipped.
      </p>
      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}
      {result !== null ? (
        <>
          {result.skippedCount > 0 ? (
            <p role="status" className="create-studio__hint">
              Skipped {result.skippedCount} {result.skippedCount === 1 ? 'file' : 'files'} that
              were missing, binary, or larger than 2 MiB.
            </p>
          ) : null}
          {result.hits.length === 0 ? (
            <p className="create-studio__hint">No results for “{result.query}”.</p>
          ) : (
            <ul className="create-studio__search-results">
              {result.hits.map((hit) => {
                const parts = splitSnippet(hit.snippet);
                const buttonCount =
                  hit.matchCount === 0
                    ? 1
                    : Math.max(1, Math.min(hit.matchIndexes.length, 20));
                return (
                  <li key={hit.containerId} className="create-studio__search-hit">
                    <div className="create-studio__search-hit-head">
                      <button
                        type="button"
                        className="create-studio__link"
                        onClick={() => openMatch(hit, 0)}
                        title="Open at the first match"
                      >
                        {hit.title}
                      </button>
                      <span className="create-studio__kind">{kindLabel(hit.kind)}</span>
                      <span className="create-studio__hint">{hit.projectName}</span>
                      <span className="create-studio__hint">
                        {hit.matchCount} {hit.matchCount === 1 ? 'match' : 'matches'}
                      </span>
                    </div>
                    <p className="create-studio__search-snippet">
                      {parts !== null ? (
                        <>
                          {parts.before}
                          <mark>{parts.match}</mark>
                          {parts.after}
                        </>
                      ) : (
                        hit.snippet
                      )}
                    </p>
                    {buttonCount > 1 ? (
                      <div className="create-studio__search-matches">
                        {Array.from({ length: buttonCount }, (_, i) => (
                          <button
                            key={i}
                            type="button"
                            className="create-studio__btn create-studio__btn--small create-studio__btn--plain"
                            onClick={() => openMatch(hit, i)}
                            title={`Open at match ${i + 1}`}
                          >
                            Match {i + 1}
                          </button>
                        ))}
                      </div>
                    ) : null}
                  </li>
                );
              })}
            </ul>
          )}
        </>
      ) : null}
    </div>
  );
}
