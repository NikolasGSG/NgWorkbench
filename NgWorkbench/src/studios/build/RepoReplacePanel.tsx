import { useCallback, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type {
  RepoReplaceApplyResult,
  RepoReplacePreview,
  RepoReplaceTarget,
} from '../../core-api/types';

interface RepoReplacePanelProps {
  repoId: string;
  onOpenHit: (path: string, line: number) => void;
  onApplied: () => void;
  onClose: () => void;
}

/// Repo-wide Search & Replace panel (BI-1): dry-run preview with per-file
/// selection and mtime/size conflict-checked atomic apply.
export function RepoReplacePanel({
  repoId,
  onOpenHit,
  onApplied,
  onClose,
}: RepoReplacePanelProps) {
  const [query, setQuery] = useState('');
  const [replacement, setReplacement] = useState('');
  const [pathFilter, setPathFilter] = useState('');
  const [wholeWord, setWholeWord] = useState(false);
  const [caseSensitive, setCaseSensitive] = useState(true);
  const [loading, setLoading] = useState(false);
  const [applying, setApplying] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [preview, setPreview] = useState<RepoReplacePreview | null>(null);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [notice, setNotice] = useState<string | null>(null);

  const runPreview = useCallback(async () => {
    if (query === '') {
      setError('Enter a search query first.');
      return;
    }
    setLoading(true);
    setError(null);
    setNotice(null);
    try {
      const res = await command<RepoReplacePreview>('preview_replace_in_repo', {
        repoId,
        query,
        replacement,
        wholeWord,
        caseSensitive,
        pathFilter: pathFilter.trim() === '' ? null : pathFilter.trim(),
        maxFiles: 150,
      });
      setPreview(res);
      setSelected(new Set(res.files.map((f) => f.path)));
    } catch (err: unknown) {
      setError(errorMessage(err));
      setPreview(null);
    } finally {
      setLoading(false);
    }
  }, [repoId, query, replacement, wholeWord, caseSensitive, pathFilter]);

  const toggleFile = (path: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  };

  const applySelected = async () => {
    if (preview === null) return;
    const targets: RepoReplaceTarget[] = preview.files
      .filter((f) => selected.has(f.path))
      .map((f) => ({
        path: f.path,
        expected_mtime: f.mtime,
        expected_size: f.size_bytes,
      }));
    if (targets.length === 0) {
      setError('Select at least one file to apply replacements.');
      return;
    }
    setApplying(true);
    setError(null);
    setNotice(null);
    try {
      const res = await command<RepoReplaceApplyResult>('apply_replace_in_repo', {
        repoId,
        query: preview.query,
        replacement: preview.replacement,
        wholeWord,
        caseSensitive,
        targets,
      });
      const conflictNote =
        res.conflicts.length > 0
          ? ` Skipped ${res.conflicts.length} changed file(s): ${res.conflicts.join(', ')}.`
          : '';
      setNotice(
        `Replaced ${res.replacements_applied} occurrence(s) across ${res.files_updated} file(s).${conflictNote}`,
      );
      setPreview(null);
      setSelected(new Set());
      onApplied();
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setApplying(false);
    }
  };

  return (
    <section className="build-view__panel code-replace" aria-label="Search and replace across repository">
      <div className="build-view__row">
        <h3 className="build-view__panel-title">Search &amp; replace across repo</h3>
        <button type="button" className="build-view__btn" onClick={onClose}>
          Close
        </button>
      </div>

      <div className="build-view__row">
        <input
          className="build-view__input"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Find text…"
          aria-label="Repo find text"
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              void runPreview();
            }
          }}
        />
        <input
          className="build-view__input"
          value={replacement}
          onChange={(e) => setReplacement(e.target.value)}
          placeholder="Replace with…"
          aria-label="Repo replace text"
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              void runPreview();
            }
          }}
        />
        <input
          className="build-view__input"
          value={pathFilter}
          onChange={(e) => setPathFilter(e.target.value)}
          placeholder="Path filter (e.g. *.rs, src/)"
          aria-label="Path filter"
        />
      </div>

      <div className="build-view__row">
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
          onClick={() => void runPreview()}
          disabled={loading || query === ''}
        >
          {loading ? 'Scanning…' : 'Preview replacements'}
        </button>
        {preview !== null && preview.files.length > 0 ? (
          <button
            type="button"
            className="build-view__btn"
            onClick={() => void applySelected()}
            disabled={applying || selected.size === 0}
          >
            {applying ? 'Applying…' : `Apply to ${selected.size} file${selected.size === 1 ? '' : 's'}`}
          </button>
        ) : null}
      </div>

      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}
      {notice !== null ? (
        <p role="status" className="build-view__note">
          {notice}
        </p>
      ) : null}

      {preview !== null ? (
        <>
          <p className="build-view__note" role="status">
            {preview.total_matches} match{preview.total_matches === 1 ? '' : 'es'} in {preview.files.length} file
            {preview.files.length === 1 ? '' : 's'} (scanned {preview.files_scanned}
            {preview.files_skipped > 0 ? `, skipped ${preview.files_skipped} binary/large` : ''})
            {preview.truncated ? ' · truncated at cap' : ''} · conflict-checked before writing
          </p>
          {preview.files.length === 0 ? (
            <p className="build-view__empty">No matches found.</p>
          ) : (
            <div className="code-replace__list">
              {preview.files.map((file) => (
                <div key={file.path} className="code-replace__file">
                  <div className="build-view__row">
                    <label className="code-replace__file-label">
                      <input
                        type="checkbox"
                        checked={selected.has(file.path)}
                        onChange={() => toggleFile(file.path)}
                      />{' '}
                      <span className="build-view__mono">{file.path}</span>
                    </label>
                    <span className="build-view__note">
                      {file.match_count} match{file.match_count === 1 ? '' : 'es'}
                    </span>
                  </div>
                  <div className="code-replace__lines">
                    {file.previews.map((lp, idx) => (
                      <div key={`${file.path}:${lp.line}:${idx}`} className="code-replace__line">
                        <button
                          type="button"
                          className="build-view__btn"
                          onClick={() => onOpenHit(file.path, lp.line)}
                        >
                          L{lp.line}
                        </button>
                        <div className="code-replace__diff">
                          <div className="code-replace__before build-view__mono">− {lp.before}</div>
                          <div className="code-replace__after build-view__mono">+ {lp.after}</div>
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
              ))}
            </div>
          )}
        </>
      ) : null}
    </section>
  );
}
