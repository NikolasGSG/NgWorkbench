import { useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type { ResearchSearchResult } from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';
import { setPendingLine } from './pending-location';

/// Literal search over note bodies and source metadata for the active
/// project (Stage C R5). Files are read in Rust; the UI only gets hits
/// with line numbers and snippets.
export function SearchView({ projectId }: { projectId: string }) {
  const { openArtifact } = useWorkspace();
  const [query, setQuery] = useState('');
  const [result, setResult] = useState<ResearchSearchResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [searching, setSearching] = useState(false);

  const runSearch = () => {
    if (query.trim().length < 2) {
      setResult(null);
      return;
    }
    setSearching(true);
    setError(null);
    void command<ResearchSearchResult>('search_research', { projectId, query: query.trim() })
      .then(setResult)
      .catch((e: unknown) => setError(errorMessage(e)))
      .finally(() => setSearching(false));
  };

  return (
    <section className="research__view" aria-label="Research search">
      <form
        className="research__search-form"
        onSubmit={(e) => {
          e.preventDefault();
          runSearch();
        }}
      >
        <label>
          Search notes and sources
          <input
            aria-label="Search notes and sources"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="At least 2 characters…"
          />
        </label>
        <button type="submit" disabled={query.trim().length < 2 || searching}>
          {searching ? 'Searching…' : 'Search'}
        </button>
      </form>

      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}

      {result !== null ? (
        <>
          <p role="status" className="research__notice">
            {result.hits.length === 0
              ? 'No matches in this project.'
              : `${result.hits.length} match${result.hits.length === 1 ? '' : 'es'}.`}
            {result.skipped_files > 0
              ? ` ${result.skipped_files} file${result.skipped_files === 1 ? '' : 's'} skipped (missing, too large, or not text).`
              : ''}
          </p>
          {result.hits.length > 0 ? (
            <ul className="research__search-results">
              {result.hits.map((hit) => (
                <li key={`${hit.entity_type}:${hit.entity_id}`}>
                  <button
                    type="button"
                    onClick={() => {
                      if (hit.line !== null) setPendingLine(hit.entity_id, hit.line);
                      void openArtifact({ entity_type: hit.entity_type, entity_id: hit.entity_id });
                    }}
                  >
                    <strong>{hit.title}</strong>{' '}
                    <span className="research__hint">
                      ({hit.entity_type === 'note' ? 'Note' : 'Source'}
                      {hit.line !== null ? `, line ${hit.line}` : ''})
                    </span>{' '}
                    — {hit.snippet}
                  </button>
                </li>
              ))}
            </ul>
          ) : null}
        </>
      ) : null}
    </section>
  );
}
