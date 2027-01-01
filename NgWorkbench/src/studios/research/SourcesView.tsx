import { useCallback, useEffect, useMemo, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type {
  BibImportReport,
  DeletedResearch,
  ResearchSavedView,
  ResearchSource,
  SourceStatus,
  SourceType,
} from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';
import type { TabRef } from '../../workspace/state';
import { LinksPanel } from './LinksPanel';
import { PinButton } from './PinButton';
import {
  bibtexCitation,
  CITATION_STYLE_OPTIONS,
  citationInStyle,
  EMPTY_SOURCES_FILTER,
  findDuplicatePairs,
  missingSourceReasons,
  parseSourcesFilter,
  SOURCE_STATUS_OPTIONS,
  SOURCE_TYPE_OPTIONS,
  sourceStatusLabel,
  sourceTypeLabel,
  validateTitle,
  validateYearInput,
  parseYearInput,
  type CitationFields,
  type CitationStyle,
  type SourcesViewFilter,
} from './research-format';
import { TagsEditor } from './TagsEditor';

interface SourceFormState {
  title: string;
  authors: string;
  yearText: string;
  sourceType: SourceType;
  url: string;
  doi: string;
  publisher: string;
  status: SourceStatus;
}

function formFromSource(source: ResearchSource): SourceFormState {
  return {
    title: source.title,
    authors: source.authors,
    yearText: source.year !== null ? String(source.year) : '',
    sourceType: source.source_type,
    url: source.url,
    doi: source.doi,
    publisher: source.publisher,
    status: source.status,
  };
}

function citationFields(form: SourceFormState): CitationFields {
  return {
    title: form.title,
    authors: form.authors,
    year: parseYearInput(form.yearText),
    source_type: form.sourceType,
    url: form.url,
    doi: form.doi,
    publisher: form.publisher,
  };
}

function validateForm(form: SourceFormState): string | null {
  return validateTitle(form.title) ?? validateYearInput(form.yearText);
}

function SourceFields({
  form,
  setForm,
  titleLabel,
}: {
  form: SourceFormState;
  setForm: (next: SourceFormState) => void;
  titleLabel: string;
}) {
  const set = (patch: Partial<SourceFormState>) => setForm({ ...form, ...patch });
  return (
    <>
      <label>
        {titleLabel}
        <input aria-label={titleLabel} value={form.title} onChange={(e) => set({ title: e.target.value })} />
      </label>
      <label>
        Authors
        <input aria-label="Authors" value={form.authors} onChange={(e) => set({ authors: e.target.value })} placeholder="Doe, J.; Roe, K." />
      </label>
      <label>
        Year
        <input aria-label="Year" value={form.yearText} onChange={(e) => set({ yearText: e.target.value })} placeholder="2024" inputMode="numeric" />
      </label>
      <label>
        Type
        <select aria-label="Source type" value={form.sourceType} onChange={(e) => set({ sourceType: e.target.value as SourceType })}>
          {SOURCE_TYPE_OPTIONS.map((o) => (
            <option key={o.value} value={o.value}>
              {o.label}
            </option>
          ))}
        </select>
      </label>
      <label>
        Status
        <select aria-label="Reading status" value={form.status} onChange={(e) => set({ status: e.target.value as SourceStatus })}>
          {SOURCE_STATUS_OPTIONS.map((o) => (
            <option key={o.value} value={o.value}>
              {o.label}
            </option>
          ))}
        </select>
      </label>
      <label>
        URL
        <input aria-label="Source URL (stored as text, never fetched)" value={form.url} onChange={(e) => set({ url: e.target.value })} placeholder="https://…" />
      </label>
      <label>
        DOI
        <input aria-label="DOI" value={form.doi} onChange={(e) => set({ doi: e.target.value })} placeholder="10.0000/…" />
      </label>
      <label>
        Publisher
        <input aria-label="Publisher" value={form.publisher} onChange={(e) => set({ publisher: e.target.value })} />
      </label>
    </>
  );
}

/// Detail/edit surface for one source: fields, citation previews, reading
/// note link, tags, and links. Used in the Sources tab and as the
/// `research_source` artifact tab surface.
export function SourceDetail({ sourceId }: { sourceId: string }) {
  const { openArtifact, registerTabTitle } = useWorkspace();
  const tabRef: TabRef = { entity_type: 'research_source', entity_id: sourceId };
  const [source, setSource] = useState<ResearchSource | null>(null);
  const [form, setForm] = useState<SourceFormState | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [citationStyle, setCitationStyle] = useState<CitationStyle>('plain');
  const [reloadKey, setReloadKey] = useState(0);

  useEffect(() => {
    let cancelled = false;
    command<ResearchSource | null>('get_research_source', { id: sourceId })
      .then((loaded) => {
        if (cancelled) return;
        setSource(loaded);
        if (loaded !== null) {
          setForm(formFromSource(loaded));
          registerTabTitle(tabRef, loaded.title);
          void command<void>('record_research_opened', {
            entityType: 'research_source',
            entityId: sourceId,
          }).catch(() => undefined);
        }
      })
      .catch((e: unknown) => {
        if (!cancelled) setError(errorMessage(e));
      });
    return () => {
      cancelled = true;
    };
    // tabRef is derived from sourceId; registerTabTitle is stable by key.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sourceId, reloadKey, registerTabTitle]);

  if (error !== null) {
    return (
      <p role="alert" className="error-text">
        {error}
      </p>
    );
  }
  if (source === null || form === null) {
    return (
      <div className="artifact">
        <p className="studio__placeholder">This source no longer exists.</p>
        <button type="button" onClick={() => setReloadKey((k) => k + 1)}>
          Try again
        </button>
      </div>
    );
  }

  const fields = citationFields(form);
  const plain = citationInStyle(fields, citationStyle);
  const bib = bibtexCitation(fields);
  const missing = missingSourceReasons(source);

  const copyText = (label: string, value: string) => {
    void navigator.clipboard
      .writeText(value)
      .then(() => setNotice(`${label} copied.`))
      .catch(() => setNotice(`Copy failed — select the ${label.toLowerCase()} text and copy manually.`));
  };

  const save = () => {
    const problem = validateForm(form);
    if (problem !== null) {
      setError(problem);
      return;
    }
    setError(null);
    void command<ResearchSource>('update_research_source', {
      id: source.id,
      title: form.title.trim(),
      authors: form.authors,
      year: parseYearInput(form.yearText),
      sourceType: form.sourceType,
      url: form.url,
      doi: form.doi,
      publisher: form.publisher,
      status: form.status,
    })
      .then((updated) => {
        setSource(updated);
        setForm(formFromSource(updated));
        registerTabTitle(tabRef, updated.title);
        setNotice('Source saved.');
      })
      .catch((e: unknown) => setError(errorMessage(e)));
  };

  return (
    <section className="research__source-detail" aria-label={`Source ${source.title}`}>
      <h3 className="research__section-title">{source.title}</h3>
      <PinButton entityType="research_source" entityId={source.id} projectId={source.project_id} />
      <dl className="artifact__meta">
        <dt>Type</dt>
        <dd>{sourceTypeLabel(source.source_type)}</dd>
        <dt>Status</dt>
        <dd>{sourceStatusLabel(source.status)}</dd>
        {missing.length > 0 ? (
          <>
            <dt>Missing details</dt>
            <dd>{missing.join(', ')}</dd>
          </>
        ) : null}
      </dl>

      <form
        className="research__form research__form--detail"
        onSubmit={(e) => {
          e.preventDefault();
          save();
        }}
      >
        <SourceFields form={form} setForm={setForm} titleLabel="Source title" />
        <span className="research__form-actions">
          <button type="submit">Save source</button>
          {source.reading_note_id !== null ? (
            <button
              type="button"
              onClick={() => void openArtifact({ entity_type: 'note', entity_id: source.reading_note_id as string })}
            >
              Open reading note
            </button>
          ) : null}
        </span>
      </form>

      {notice !== null ? (
        <p role="status" className="research__notice">
          {notice}
        </p>
      ) : null}
      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}

      <div className="research__citation">
        <h4>Citation (preview)</h4>
        <label>
          Style{' '}
          <select
            aria-label="Citation style"
            value={citationStyle}
            onChange={(e) => setCitationStyle(e.target.value as CitationStyle)}
          >
            {CITATION_STYLE_OPTIONS.map((o) => (
              <option key={o.value} value={o.value}>
                {o.label}
              </option>
            ))}
          </select>
        </label>
        <p className="research__citation-text">{plain}</p>
        <button type="button" onClick={() => copyText('Citation', plain)}>
          Copy citation
        </button>{' '}
        <button type="button" onClick={() => copyText('BibTeX', bib)}>
          Copy BibTeX
        </button>
        <details>
          <summary>BibTeX preview</summary>
          <pre className="research__bibtex">{bib}</pre>
        </details>
      </div>

      <TagsEditor entityType="research_source" entityId={source.id} />
      <LinksPanel entityType="research_source" entityId={source.id} projectId={source.project_id} />
    </section>
  );
}

const EMPTY_FORM: SourceFormState = {
  title: '',
  authors: '',
  yearText: '',
  sourceType: 'web',
  url: '',
  doi: '',
  publisher: '',
  status: 'to_read',
};

const STATUS_ORDER: SourceStatus[] = ['to_read', 'reading', 'read'];

/// Source library for the active project (Stage C R4 + U4 upgrade): create
/// form, filter + saved views, table/pipeline views, bulk actions, BibTeX
/// import/export, duplicate merge, restore, and the selected detail surface.
export function SourcesView({ projectId }: { projectId: string }) {
  const [sources, setSources] = useState<ResearchSource[]>([]);
  const [deletedSources, setDeletedSources] = useState<ResearchSource[]>([]);
  const [savedViews, setSavedViews] = useState<ResearchSavedView[]>([]);
  const [form, setForm] = useState<SourceFormState>(EMPTY_FORM);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [reloadKey, setReloadKey] = useState(0);
  const [armedDeleteId, setArmedDeleteId] = useState<string | null>(null);
  const [viewMode, setViewMode] = useState<'table' | 'pipeline'>('table');
  const [filter, setFilter] = useState<SourcesViewFilter>(EMPTY_SOURCES_FILTER);
  const [saveViewName, setSaveViewName] = useState('');
  const [selectedBulk, setSelectedBulk] = useState<string[]>([]);
  const [bulkStatus, setBulkStatus] = useState<SourceStatus>('read');
  const [bulkDeleteArmed, setBulkDeleteArmed] = useState(false);
  const [bibPaste, setBibPaste] = useState('');
  const [bibFilePath, setBibFilePath] = useState('');
  const [bibDestDir, setBibDestDir] = useState('');
  const [bibReport, setBibReport] = useState<BibImportReport | null>(null);

  const refresh = useCallback(async () => {
    try {
      const [loaded, deleted, views] = await Promise.all([
        command<ResearchSource[]>('list_research_sources', { projectId }),
        command<DeletedResearch>('list_deleted_research', { projectId }),
        command<ResearchSavedView[]>('list_research_saved_views', { projectId, kind: 'sources' }),
      ]);
      setSources(loaded);
      setDeletedSources(deleted.sources);
      setSavedViews(views);
      setError(null);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, [projectId]);

  useEffect(() => {
    void refresh();
  }, [refresh, reloadKey]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    onEvent<null>(WORKSPACE_CHANGED_EVENT, () => setReloadKey((k) => k + 1))
      .then((off) => {
        unlisten = off;
      })
      .catch(() => undefined);
    return () => unlisten?.();
  }, []);

  const visible = useMemo(() => {
    const needle = filter.text.trim().toLowerCase();
    return sources.filter((s) => {
      if (filter.status !== '' && s.status !== filter.status) return false;
      if (filter.type !== '' && s.source_type !== filter.type) return false;
      if (needle === '') return true;
      const haystack = `${s.title} ${s.authors} ${s.url} ${s.doi} ${s.publisher}`.toLowerCase();
      return haystack.includes(needle);
    });
  }, [sources, filter]);

  const duplicatePairs = useMemo(() => findDuplicatePairs(sources), [sources]);
  const byId = useMemo(() => new Map(sources.map((s) => [s.id, s])), [sources]);

  const createSource = (e: React.FormEvent) => {
    e.preventDefault();
    const problem = validateForm(form);
    if (problem !== null) {
      setError(problem);
      return;
    }
    setError(null);
    void command<ResearchSource>('create_research_source', {
      projectId,
      title: form.title.trim(),
      authors: form.authors,
      year: parseYearInput(form.yearText),
      sourceType: form.sourceType,
      url: form.url,
      doi: form.doi,
      publisher: form.publisher,
      status: form.status,
    })
      .then((created) => {
        setForm(EMPTY_FORM);
        setSelectedId(created.id);
        setNotice(`Created source ${created.title} with a reading note.`);
        setReloadKey((k) => k + 1);
      })
      .catch((err: unknown) => setError(errorMessage(err)));
  };

  const deleteSource = (source: ResearchSource) => {
    void command<void>('delete_research_source', { id: source.id })
      .then(() => {
        setArmedDeleteId(null);
        if (selectedId === source.id) setSelectedId(null);
        setNotice(`Deleted source ${source.title}. Its reading note was kept.`);
        setReloadKey((k) => k + 1);
      })
      .catch((err: unknown) => setError(errorMessage(err)));
  };

  const setStatus = (source: ResearchSource, status: SourceStatus) => {
    void command<ResearchSource>('set_research_source_status', { id: source.id, status })
      .then(() => setReloadKey((k) => k + 1))
      .catch((err: unknown) => setError(errorMessage(err)));
  };

  const toggleBulk = (id: string) =>
    setSelectedBulk((current) =>
      current.includes(id) ? current.filter((x) => x !== id) : [...current, id],
    );

  const applyBulkStatus = () => {
    void Promise.all(
      selectedBulk.map((id) =>
        command('set_research_source_status', { id, status: bulkStatus }),
      ),
    )
      .then(() => {
        setNotice(`Set ${selectedBulk.length} source(s) to ${sourceStatusLabel(bulkStatus)}.`);
        setSelectedBulk([]);
        setReloadKey((k) => k + 1);
      })
      .catch((err: unknown) => setError(errorMessage(err)));
  };

  const applyBulkDelete = () => {
    void Promise.all(selectedBulk.map((id) => command('delete_research_source', { id })))
      .then(() => {
        setNotice(`Deleted ${selectedBulk.length} source(s). Reading notes were kept.`);
        setSelectedBulk([]);
        setBulkDeleteArmed(false);
        setReloadKey((k) => k + 1);
      })
      .catch((err: unknown) => setError(errorMessage(err)));
  };

  const saveCurrentView = () => {
    const name = saveViewName.trim();
    if (name === '') return;
    void command<ResearchSavedView>('create_research_saved_view', {
      projectId,
      kind: 'sources',
      name,
      filterJson: JSON.stringify(filter),
    })
      .then(() => {
        setSaveViewName('');
        setNotice(`Saved view ${name}.`);
        setReloadKey((k) => k + 1);
      })
      .catch((err: unknown) => setError(errorMessage(err)));
  };

  const importBib = (fromPaste: boolean) => {
    setError(null);
    setBibReport(null);
    const request = fromPaste
      ? command<BibImportReport>('import_research_bibtex', { projectId, content: bibPaste })
      : command<BibImportReport>('import_research_bibtex_file', {
          projectId,
          sourcePath: bibFilePath.trim(),
        });
    void request
      .then((report) => {
        setBibReport(report);
        setNotice(
          `BibTeX import: ${report.created} created, ${report.skipped_duplicates} duplicate(s) skipped.`,
        );
        setReloadKey((k) => k + 1);
      })
      .catch((err: unknown) => setError(errorMessage(err)));
  };

  const exportBib = () => {
    setError(null);
    void command<string>('export_research_bibtex', {
      projectId,
      destDir: bibDestDir.trim(),
    })
      .then((path) => setNotice(`Exported bibliography to ${path}`))
      .catch((err: unknown) => setError(errorMessage(err)));
  };

  const mergePair = (keepId: string, dropId: string) => {
    const keep = byId.get(keepId);
    const drop = byId.get(dropId);
    if (!window.confirm(`Merge "${drop?.title}" into "${keep?.title}"? Tags and links move; the duplicate source is deleted (its reading note stays).`)) {
      return;
    }
    void command<ResearchSource>('merge_research_sources', { keepId, dropId })
      .then(() => {
        setNotice(`Merged ${drop?.title} into ${keep?.title}.`);
        setReloadKey((k) => k + 1);
      })
      .catch((err: unknown) => setError(errorMessage(err)));
  };

  return (
    <section className="research__view" aria-label="Sources">
      <form className="research__form" onSubmit={createSource}>
        <SourceFields form={form} setForm={setForm} titleLabel="New source title" />
        <span className="research__form-actions">
          <button type="submit" disabled={form.title.trim() === ''}>
            Add source
          </button>
          <span className="research__hint">
            A reading note file is created with the source. URLs are stored as text and never fetched.
          </span>
        </span>
      </form>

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

      <div className="research__filterbar">
        <label>
          Search sources
          <input
            aria-label="Filter sources by text"
            value={filter.text}
            onChange={(e) => setFilter({ ...filter, text: e.target.value })}
            placeholder="title, author, DOI…"
          />
        </label>
        <label>
          Status
          <select
            aria-label="Filter sources by status"
            value={filter.status}
            onChange={(e) => setFilter({ ...filter, status: e.target.value })}
          >
            <option value="">All statuses</option>
            {SOURCE_STATUS_OPTIONS.map((o) => (
              <option key={o.value} value={o.value}>
                {o.label}
              </option>
            ))}
          </select>
        </label>
        <label>
          Type
          <select
            aria-label="Filter sources by type"
            value={filter.type}
            onChange={(e) => setFilter({ ...filter, type: e.target.value })}
          >
            <option value="">All types</option>
            {SOURCE_TYPE_OPTIONS.map((o) => (
              <option key={o.value} value={o.value}>
                {o.label}
              </option>
            ))}
          </select>
        </label>
        <span role="group" aria-label="Sources view mode">
          <button type="button" aria-pressed={viewMode === 'table'} onClick={() => setViewMode('table')}>
            Table
          </button>{' '}
          <button type="button" aria-pressed={viewMode === 'pipeline'} onClick={() => setViewMode('pipeline')}>
            Pipeline
          </button>
        </span>
      </div>

      {(
        <div className="research__savedviews">
          <span className="research__hint">Saved views:</span>{' '}
          {savedViews.map((view) => (
            <span key={view.id} className="research__savedview-chip">
              <button
                type="button"
                onClick={() => setFilter(parseSourcesFilter(view.filter_json))}
              >
                {view.name}
              </button>{' '}
              <button
                type="button"
                aria-label={`Delete saved view ${view.name}`}
                onClick={() =>
                  void command<void>('delete_research_saved_view', { id: view.id }).then(() =>
                    setReloadKey((k) => k + 1),
                  )
                }
              >
                ×
              </button>
            </span>
          ))}
          <input
            aria-label="Saved view name"
            value={saveViewName}
            onChange={(e) => setSaveViewName(e.target.value)}
            placeholder="View name"
          />
          <button type="button" onClick={saveCurrentView} disabled={saveViewName.trim() === ''}>
            Save current filter
          </button>
        </div>
      )}

      <details className="research__bibtex-box">
        <summary>BibTeX import / export</summary>
        <label>
          Paste BibTeX
          <textarea
            aria-label="BibTeX to import"
            value={bibPaste}
            onChange={(e) => setBibPaste(e.target.value)}
            rows={6}
            placeholder={'@article{key, title = {…}, …}'}
          />
        </label>
        <div className="research__actions-inline">
          <button type="button" disabled={bibPaste.trim() === ''} onClick={() => importBib(true)}>
            Import pasted BibTeX
          </button>
        </div>
        <label>
          BibTeX file path
          <input
            aria-label="BibTeX file path"
            value={bibFilePath}
            onChange={(e) => setBibFilePath(e.target.value)}
            placeholder="/path/to/library.bib"
          />
        </label>
        <div className="research__actions-inline">
          <button type="button" disabled={bibFilePath.trim() === ''} onClick={() => importBib(false)}>
            Import BibTeX file
          </button>
        </div>
        <label>
          Export folder
          <input
            aria-label="BibTeX export folder"
            value={bibDestDir}
            onChange={(e) => setBibDestDir(e.target.value)}
            placeholder="/path/to/folder"
          />
        </label>
        <div className="research__actions-inline">
          <button type="button" disabled={bibDestDir.trim() === ''} onClick={exportBib}>
            Export research.bib
          </button>
        </div>
        {bibReport !== null && bibReport.errors.length > 0 ? (
          <ul className="research__bib-errors">
            {bibReport.errors.map((err, idx) => (
              <li key={idx} role="alert" className="error-text">
                {err}
              </li>
            ))}
          </ul>
        ) : null}
      </details>

      {duplicatePairs.length > 0 ? (
        <section aria-label="Possible duplicates">
          <h3 className="research__section-title">Possible duplicates</h3>
          <ul className="research__check-list">
            {duplicatePairs.map((pair) => (
              <li key={`${pair.keepId}:${pair.dropId}`}>
                <strong>{byId.get(pair.keepId)?.title}</strong> +{' '}
                <strong>{byId.get(pair.dropId)?.title}</strong> ({pair.reason}){' '}
                <button type="button" onClick={() => mergePair(pair.keepId, pair.dropId)}>
                  Merge into first
                </button>
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      {selectedBulk.length > 0 ? (
        <div className="research__bulkbar" role="status">
          <span>{selectedBulk.length} selected</span>{' '}
          <label>
            Set status{' '}
            <select aria-label="Bulk status" value={bulkStatus} onChange={(e) => setBulkStatus(e.target.value as SourceStatus)}>
              {SOURCE_STATUS_OPTIONS.map((o) => (
                <option key={o.value} value={o.value}>
                  {o.label}
                </option>
              ))}
            </select>
          </label>{' '}
          <button type="button" onClick={applyBulkStatus}>
            Apply status
          </button>{' '}
          {bulkDeleteArmed ? (
            <>
              <button type="button" className="research__btn-danger" onClick={applyBulkDelete}>
                Confirm delete selected
              </button>
              <button type="button" onClick={() => setBulkDeleteArmed(false)}>
                Keep
              </button>
            </>
          ) : (
            <button type="button" onClick={() => setBulkDeleteArmed(true)}>
              Delete selected
            </button>
          )}
        </div>
      ) : null}

      {sources.length === 0 ? (
        <p className="studio__placeholder">No sources yet. Add the first one above.</p>
      ) : viewMode === 'pipeline' ? (
        <div className="research__pipeline">
          {STATUS_ORDER.map((status) => {
            const column = visible.filter((s) => s.status === status);
            const idx = STATUS_ORDER.indexOf(status);
            return (
              <section key={status} className="research__pipeline-col" aria-label={sourceStatusLabel(status)}>
                <h3>
                  {sourceStatusLabel(status)} ({column.length})
                </h3>
                {column.length === 0 ? (
                  <p className="studio__placeholder">None.</p>
                ) : (
                  column.map((source) => (
                    <article key={source.id} className="research__pipeline-card">
                      <button
                        type="button"
                        className="research__title-btn"
                        aria-pressed={selectedId === source.id}
                        onClick={() => setSelectedId(source.id)}
                      >
                        {source.title}
                      </button>
                      <p className="research__hint">
                        {source.authors !== '' ? source.authors : '—'}
                        {source.year !== null ? ` · ${source.year}` : ''} · {sourceTypeLabel(source.source_type)}
                      </p>
                      <span className="research__actions">
                        {idx > 0 ? (
                          <button type="button" onClick={() => setStatus(source, STATUS_ORDER[idx - 1])}>
                            ← {sourceStatusLabel(STATUS_ORDER[idx - 1])}
                          </button>
                        ) : null}
                        {idx < STATUS_ORDER.length - 1 ? (
                          <button type="button" onClick={() => setStatus(source, STATUS_ORDER[idx + 1])}>
                            {sourceStatusLabel(STATUS_ORDER[idx + 1])} →
                          </button>
                        ) : null}
                      </span>
                    </article>
                  ))
                )}
              </section>
            );
          })}
        </div>
      ) : (
        <div className="research__table-wrap">
          <table className="research__table">
            <thead>
              <tr>
                <th scope="col">
                  <span className="research__hint">Select</span>
                </th>
                <th scope="col">Title</th>
                <th scope="col">Authors</th>
                <th scope="col">Year</th>
                <th scope="col">Type</th>
                <th scope="col">Status</th>
                <th scope="col">Actions</th>
              </tr>
            </thead>
            <tbody>
              {visible.map((source) => (
                <tr key={source.id}>
                  <td>
                    <input
                      type="checkbox"
                      aria-label={`Select ${source.title} for bulk actions`}
                      checked={selectedBulk.includes(source.id)}
                      onChange={() => toggleBulk(source.id)}
                    />
                  </td>
                  <td>
                    <button
                      type="button"
                      className="research__title-btn"
                      aria-pressed={selectedId === source.id}
                      onClick={() => setSelectedId(source.id)}
                    >
                      {source.title}
                    </button>
                  </td>
                  <td>{source.authors !== '' ? source.authors : '—'}</td>
                  <td>{source.year !== null ? source.year : '—'}</td>
                  <td>{sourceTypeLabel(source.source_type)}</td>
                  <td>{sourceStatusLabel(source.status)}</td>
                  <td>
                    <span className="research__actions">
                      <button type="button" onClick={() => setSelectedId(source.id)}>
                        Details
                      </button>
                      {armedDeleteId === source.id ? (
                        <>
                          <button type="button" className="research__btn-danger" onClick={() => deleteSource(source)}>
                            Confirm delete
                          </button>
                          <button type="button" onClick={() => setArmedDeleteId(null)}>
                            Keep
                          </button>
                        </>
                      ) : (
                        <button type="button" onClick={() => setArmedDeleteId(source.id)}>
                          Delete
                        </button>
                      )}
                    </span>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          {visible.length === 0 ? (
            <p className="studio__placeholder">No sources match the current filter.</p>
          ) : null}
        </div>
      )}

      {deletedSources.length > 0 ? (
        <section aria-label="Deleted sources">
          <h3 className="research__section-title">Deleted sources</h3>
          <ul className="research__check-list">
            {deletedSources.map((source) => (
              <li key={source.id}>
                {source.title}{' '}
                <button
                  type="button"
                  onClick={() =>
                    void command<ResearchSource>('restore_research_source', { id: source.id })
                      .then(() => {
                        setNotice(`Restored source ${source.title}.`);
                        setReloadKey((k) => k + 1);
                      })
                      .catch((err: unknown) => setError(errorMessage(err)))
                  }
                >
                  Restore
                </button>
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      {selectedId !== null ? <SourceDetail sourceId={selectedId} /> : null}
    </section>
  );
}
