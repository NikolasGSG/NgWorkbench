import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type { RepoSearchResult } from '../../core-api/types';

interface ReferencesPanelProps {
  repoId: string;
  currentPath: string;
  initialQuery: string;
  onOpenHit: (path: string, line: number) => void;
  onClose: () => void;
}

/// Find-references-lite panel (BN-7, X9): capped word/text search across the
/// linked repository's non-heavy text files. No LSP or index database.
export function ReferencesPanel({
  repoId,
  currentPath,
  initialQuery,
  onOpenHit,
  onClose,
}: ReferencesPanelProps) {
  const [query, setQuery] = useState(initialQuery);
  const [wholeWord, setWholeWord] = useState(true);
  const [caseSensitive, setCaseSensitive] = useState(true);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<RepoSearchResult | null>(null);

  const runSearch = useCallback(
    async (q: string, word: boolean, cs: boolean) => {
      const trimmed = q.trim();
      if (trimmed === '') {
        setResult(null);
        setError(null);
        return;
      }
      setLoading(true);
      setError(null);
      try {
        const res = await command<RepoSearchResult>('search_repo_files', {
          repoId,
          query: trimmed,
          wholeWord: word,
          caseSensitive: cs,
          limit: 200,
        });
        setResult(res);
      } catch (err: unknown) {
        setError(errorMessage(err));
        setResult(null);
      } finally {
        setLoading(false);
      }
    },
    [repoId],
  );

  useEffect(() => {
    setQuery(initialQuery);
    if (initialQuery.trim() !== '') {
      void runSearch(initialQuery, wholeWord, caseSensitive);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [initialQuery]);

  return (
    <section className="build-view__panel code-refs" aria-label="Find references across repository">
      <div className="build-view__row">
        <h3 className="build-view__panel-title">References (repo search)</h3>
        <input
          className="build-view__input"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Symbol or text…"
          aria-label="Reference search query"
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              void runSearch(query, wholeWord, caseSensitive);
            } else if (e.key === 'Escape') {
              onClose();
            }
          }}
        />
        <label className="build-view__note">
          <input
            type="checkbox"
            checked={wholeWord}
            onChange={(e) => setWholeWord(e.target.checked)}
          />{' '}
          Whole word
        </label>
        <label className="build-view__note">
          <input
            type="checkbox"
            checked={caseSensitive}
            onChange={(e) => setCaseSensitive(e.target.checked)}
          />{' '}
          Match case
        </label>
        <button
          type="button"
          className="build-view__btn"
          onClick={() => void runSearch(query, wholeWord, caseSensitive)}
          disabled={loading || query.trim() === ''}
        >
          {loading ? 'Searching…' : 'Search'}
        </button>
        <button type="button" className="build-view__btn" onClick={onClose}>
          Close
        </button>
      </div>

      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}

      {result !== null ? (
        <>
          <p className="build-view__note" role="status">
            {result.hits.length} match{result.hits.length === 1 ? '' : 'es'} across {result.files_scanned} file
            {result.files_scanned === 1 ? '' : 's'}
            {result.files_skipped > 0 ? ` (${result.files_skipped} binary/large skipped)` : ''}
            {result.truncated ? ' · truncated at cap' : ''} · text scan (no LSP)
          </p>
          {result.hits.length === 0 ? (
            <p className="build-view__empty">No matches for “{result.query}”.</p>
          ) : (
            <div className="code-refs__list">
              {result.hits.map((hit, i) => (
                <div key={`${hit.path}:${hit.line}:${i}`} className="build-view__link-row">
                  <button
                    type="button"
                    className="build-view__btn"
                    onClick={() => onOpenHit(hit.path, hit.line)}
                  >
                    {hit.path === currentPath ? `(this file):${hit.line}` : `${hit.path}:${hit.line}`}
                  </button>
                  <span className="build-view__mono code-refs__snippet">{hit.line_text}</span>
                </div>
              ))}
            </div>
          )}
        </>
      ) : (
        <p className="build-view__note">Place the cursor on a symbol or enter a word to search across this repo.</p>
      )}
    </section>
  );
}
