import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type { RepoDiff } from '../../core-api/types';

interface DiffViewProps {
  repoId: string;
  /** Restrict to one repo-relative file, or null for the whole repo. */
  relativePath: string | null;
}

/// Read-only unified diff (BN-5): working-tree or staged changes from the
/// fixed-argv `git diff` backend command. Lines render with +/- prefixes
/// and text labels (kind badge per file), never colour alone.
export function DiffView({ repoId, relativePath }: DiffViewProps) {
  const [diff, setDiff] = useState<RepoDiff | null>(null);
  const [staged, setStaged] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      setDiff(
        await command<RepoDiff>('get_repo_diff', {
          repoId,
          relativePath,
          staged,
        }),
      );
    } catch (err: unknown) {
      setError(errorMessage(err));
      setDiff(null);
    } finally {
      setLoading(false);
    }
  }, [repoId, relativePath, staged]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  return (
    <section className="build-view__panel code-diff" aria-label="Diff">
      <div className="build-view__row">
        <h3 className="build-view__panel-title">Diff</h3>
        <label className="build-view__note">
          <input type="checkbox" checked={staged} onChange={(e) => setStaged(e.target.checked)} /> Staged changes
        </label>
        <button type="button" className="build-view__btn" onClick={() => void refresh()} disabled={loading}>
          {loading ? 'Refreshing…' : 'Refresh diff'}
        </button>
        {diff?.truncated ? <span className="build-view__note">Output truncated (size limit).</span> : null}
      </div>
      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}
      {diff !== null && diff.files.length === 0 && error === null ? (
        <p className="build-view__empty">
          {staged ? 'No staged changes.' : 'No unstaged changes.'}
        </p>
      ) : null}
      {diff?.files.map((file) => (
        <div key={`${file.old_path}->${file.new_path}`} className="code-diff__file">
          <div className="build-view__row">
            <span className="build-view__badge">{file.change_kind}</span>
            <span className="build-view__mono">
              {file.old_path === file.new_path ? file.new_path : `${file.old_path} → ${file.new_path}`}
            </span>
          </div>
          {file.binary ? (
            <p className="build-view__empty">Binary file — diff not shown.</p>
          ) : (
            file.hunks.map((hunk, hi) => (
              <div key={hi}>
                <p className="code-diff__hunk">
                  @@ -{hunk.old_start},{hunk.old_len} +{hunk.new_start},{hunk.new_len} @@
                </p>
                {hunk.lines.map((line, li) => (
                  <div
                    key={li}
                    className={
                      line.kind === 'add'
                        ? 'code-diff__line code-diff__line--add'
                        : line.kind === 'del'
                          ? 'code-diff__line code-diff__line--del'
                          : 'code-diff__line'
                    }
                  >
                    <span className="code-diff__sign" aria-hidden="true">
                      {line.kind === 'add' ? '+' : line.kind === 'del' ? '−' : ' '}
                    </span>
                    <span className="build-view__mono">{line.text}</span>
                  </div>
                ))}
              </div>
            ))
          )}
        </div>
      ))}
    </section>
  );
}
