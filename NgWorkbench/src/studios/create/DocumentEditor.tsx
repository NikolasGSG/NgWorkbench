import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
} from 'react';
import { MarkdownPreview, headingElementId } from './MarkdownPreview';
import { documentLineColumn, wordCountLabel, type EditorStatus } from './editor-status';
import type { EditorJumpRequest } from './editor-search-location';
import {
  blockStyleAt,
  documentStats,
  findMatches,
  insertCodeBlock,
  insertHorizontalRule,
  insertMarkdownLink,
  insertTableSnippet,
  nextMatchIndex,
  outlineFromBlocks,
  parseMarkdown,
  replaceAllMatches,
  replaceMatch,
  toggleLinePrefix,
  wrapInline,
  type FindMatch,
  type LinePrefixCommand,
  type TextEdit,
} from './markdown-model';

interface DocumentEditorProps {
  initialText: string;
  onChange: (text: string) => void;
  onStatusChange?: (status: EditorStatus) => void;
  wordWrap?: boolean;
  fontSize?: number;
  tabSize?: number;
  readOnly?: boolean;
  /// Incremented by the palette Find command to open the find bar.
  findRequest?: number;
  /// One-shot search jump from Create search (E9).
  jumpRequest?: EditorJumpRequest | null;
}

type ViewMode = 'split' | 'source' | 'preview';
type BlockStyle = LinePrefixCommand | 'paragraph';

const BLOCK_STYLE_OPTIONS: Array<{ value: BlockStyle; label: string }> = [
  { value: 'paragraph', label: 'Paragraph' },
  { value: 'h1', label: 'Heading 1' },
  { value: 'h2', label: 'Heading 2' },
  { value: 'h3', label: 'Heading 3' },
  { value: 'bullet', label: 'Bulleted list' },
  { value: 'ordered', label: 'Numbered list' },
  { value: 'task', label: 'Task list' },
  { value: 'quote', label: 'Quote' },
];

const VIEW_OPTIONS: Array<{ value: ViewMode; label: string }> = [
  { value: 'split', label: 'Split' },
  { value: 'source', label: 'Source' },
  { value: 'preview', label: 'Preview' },
];

/// Document workbench: Markdown source is the file; preview, outline,
/// formatting toolbar, find/replace, and statistics are derived view state.
/// Preview is safe React output (no raw HTML) and never edits the file.
export function DocumentEditor({
  initialText,
  onChange,
  onStatusChange,
  wordWrap = true,
  fontSize = 14,
  tabSize = 2,
  readOnly = false,
  findRequest = 0,
  jumpRequest = null,
}: DocumentEditorProps) {
  const [text, setText] = useState(initialText);
  const [view, setView] = useState<ViewMode>('split');
  const [caret, setCaret] = useState(0);
  const [findOpen, setFindOpen] = useState(false);
  const [query, setQuery] = useState('');
  const [replacement, setReplacement] = useState('');
  const [caseSensitive, setCaseSensitive] = useState(false);
  const [activeMatch, setActiveMatch] = useState(-1);
  const [findNote, setFindNote] = useState<string | null>(null);
  const [pendingHeading, setPendingHeading] = useState<number | null>(null);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const findInputRef = useRef<HTMLInputElement | null>(null);
  const lastJumpRef = useRef(0);

  const blocks = useMemo(() => parseMarkdown(text), [text]);
  const outline = useMemo(() => outlineFromBlocks(blocks), [blocks]);
  const stats = useMemo(() => documentStats(text), [text]);
  const matches = useMemo(
    () => findMatches(text, query, { caseSensitive }),
    [text, query, caseSensitive],
  );
  const blockStyle = blockStyleAt(text, caret);
  const caretPosition = documentLineColumn(text, caret);

  useEffect(() => {
    if (onStatusChange === undefined) return;
    onStatusChange({
      position: { kind: 'document', line: caretPosition.line, column: caretPosition.column },
      detail: wordCountLabel(stats.words, stats.words > 0 ? stats.readingMinutes : null),
    });
  }, [
    onStatusChange,
    caretPosition.line,
    caretPosition.column,
    stats.words,
    stats.readingMinutes,
  ]);

  useEffect(() => {
    setActiveMatch((current) => {
      if (matches.length === 0) return -1;
      if (current < 0) return -1;
      return Math.min(current, matches.length - 1);
    });
  }, [matches.length]);

  // Cmd/Ctrl+F opens the in-editor find bar instead of the webview page find.
  useEffect(() => {
    const handler = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && !event.altKey && event.key.toLowerCase() === 'f') {
        event.preventDefault();
        setFindOpen(true);
        setFindNote(null);
        requestAnimationFrame(() => {
          findInputRef.current?.focus();
          findInputRef.current?.select();
        });
      }
    };
    window.addEventListener('keydown', handler);
    return () => window.removeEventListener('keydown', handler);
  }, []);

  // Palette Find command: open and focus the find bar (works in read-only).
  useEffect(() => {
    if (findRequest <= 0) return;
    setFindOpen(true);
    setFindNote(null);
    requestAnimationFrame(() => {
      findInputRef.current?.focus();
      findInputRef.current?.select();
    });
  }, [findRequest]);

  // Search jump (E9): focus the source, select the match, and scroll it in.
  useEffect(() => {
    if (jumpRequest === null || jumpRequest.location.kind !== 'text') return;
    if (lastJumpRef.current === jumpRequest.seq) return;
    lastJumpRef.current = jumpRequest.seq;
    const { offset, length } = jumpRequest.location;
    setActiveMatch(-1);
    if (view === 'preview') setView('split');
    setCaret(offset);
    requestAnimationFrame(() => {
      const el = textareaRef.current;
      if (el === null) return;
      const start = Math.min(offset, el.value.length);
      const end = Math.min(offset + length, el.value.length);
      el.focus();
      el.setSelectionRange(start, end);
      const lineHeight = Number.parseFloat(window.getComputedStyle(el).lineHeight) || 20;
      const line = el.value.slice(0, start).split('\n').length - 1;
      el.scrollTop = Math.max(0, line * lineHeight - el.clientHeight / 3);
    });
  }, [jumpRequest, view]);

  // Scroll the preview heading after switching from source-only view.
  useEffect(() => {
    if (pendingHeading === null || view === 'source') return;
    const target = document.getElementById(headingElementId(pendingHeading));
    if (target !== null) {
      target.scrollIntoView({ block: 'start' });
    }
    setPendingHeading(null);
  }, [pendingHeading, view]);

  const applyEdit = useCallback(
    (edit: TextEdit) => {
      if (readOnly) return;
      setText(edit.text);
      onChange(edit.text);
      setCaret(edit.selectionStart);
      setFindNote(null);
      requestAnimationFrame(() => {
        const el = textareaRef.current;
        if (el === null) return;
        el.focus();
        el.setSelectionRange(edit.selectionStart, edit.selectionEnd);
      });
    },
    [onChange, readOnly],
  );

  const selection = useCallback((): [number, number] => {
    const el = textareaRef.current;
    if (el === null) return [text.length, text.length];
    return [el.selectionStart, el.selectionEnd];
  }, [text.length]);

  const applyTransform = (transform: (source: string, start: number, end: number) => TextEdit) => {
    const [start, end] = selection();
    applyEdit(transform(text, start, end));
  };

  const applyBlockStyle = (next: BlockStyle) => {
    if (next === blockStyle) return;
    if (next === 'paragraph') {
      if (blockStyle !== 'paragraph') {
        applyTransform((source, start, end) => toggleLinePrefix(source, start, end, blockStyle));
      }
      return;
    }
    applyTransform((source, start, end) => toggleLinePrefix(source, start, end, next));
  };

  const selectMatch = useCallback(
    (match: FindMatch, index: number) => {
      setActiveMatch(index);
      if (view === 'preview') setView('split');
      setCaret(match.start);
      requestAnimationFrame(() => {
        const el = textareaRef.current;
        if (el === null) return;
        el.focus();
        el.setSelectionRange(match.start, match.end);
        const lineHeight = Number.parseFloat(window.getComputedStyle(el).lineHeight) || 20;
        const line = el.value.slice(0, match.start).split('\n').length - 1;
        el.scrollTop = Math.max(0, line * lineHeight - el.clientHeight / 3);
      });
    },
    [view],
  );

  const goToNextMatch = (direction: 1 | -1) => {
    if (matches.length === 0) return;
    let index: number;
    if (activeMatch < 0 || activeMatch >= matches.length) {
      const [start] = selection();
      if (direction === 1) {
        const found = nextMatchIndex(matches, start);
        index = found === -1 ? 0 : found;
      } else {
        let found = -1;
        for (let i = matches.length - 1; i >= 0; i--) {
          if (matches[i].start < start) {
            found = i;
            break;
          }
        }
        index = found === -1 ? matches.length - 1 : found;
      }
    } else {
      index = (activeMatch + direction + matches.length) % matches.length;
    }
    selectMatch(matches[index], index);
    setFindNote(null);
  };

  const replaceCurrent = () => {
    if (matches.length === 0) return;
    const index = activeMatch < 0 ? 0 : Math.min(activeMatch, matches.length - 1);
    const match = matches[index];
    const edit = replaceMatch(text, match, replacement);
    if (view === 'preview') setView('split');
    applyEdit(edit);
    setFindNote('Replaced 1 match.');
    // The caret is now after the replacement; pick the next remaining match.
    requestAnimationFrame(() => {
      const remaining = findMatches(edit.text, query, { caseSensitive });
      if (remaining.length === 0) return;
      const next = nextMatchIndex(remaining, edit.selectionStart);
      if (next !== -1) selectMatch(remaining[next], next);
    });
  };

  const replaceEverywhere = () => {
    const result = replaceAllMatches(text, query, replacement, { caseSensitive });
    if (result.count === 0) return;
    if (view === 'preview') setView('split');
    applyEdit({
      text: result.text,
      selectionStart: result.selectionStart,
      selectionEnd: result.selectionEnd,
    });
    setActiveMatch(-1);
    setFindNote(`Replaced ${result.count} ${result.count === 1 ? 'match' : 'matches'}.`);
  };

  const closeFind = () => {
    setFindOpen(false);
    setFindNote(null);
    requestAnimationFrame(() => textareaRef.current?.focus());
  };

  const onEditorKeyDown = (event: ReactKeyboardEvent<HTMLTextAreaElement>) => {
    if (
      event.key === 'Tab' &&
      !event.shiftKey &&
      !event.metaKey &&
      !event.ctrlKey &&
      !event.altKey
    ) {
      event.preventDefault();
      const [start, end] = selection();
      const insert = ' '.repeat(tabSize);
      applyEdit({
        text: text.slice(0, start) + insert + text.slice(end),
        selectionStart: start + insert.length,
        selectionEnd: start + insert.length,
      });
      return;
    }
    if (event.key === 'Escape' && !event.metaKey && !event.ctrlKey && !event.altKey) {
      // Release the source so the next Tab moves to the next control.
      event.currentTarget.blur();
      return;
    }
    if (!(event.metaKey || event.ctrlKey) || event.altKey) return;
    const key = event.key.toLowerCase();
    if (key === 'b') {
      event.preventDefault();
      applyTransform((source, start, end) => wrapInline(source, start, end, '**', 'bold text'));
    } else if (key === 'i') {
      event.preventDefault();
      applyTransform((source, start, end) => wrapInline(source, start, end, '*', 'italic text'));
    } else if (key === 'k') {
      event.preventDefault();
      applyTransform((source, start, end) => insertMarkdownLink(source, start, end));
    } else if (key === 'e') {
      event.preventDefault();
      applyTransform((source, start, end) => wrapInline(source, start, end, '`', 'code'));
    }
  };

  const onSourceChange = (next: string) => {
    setText(next);
    onChange(next);
    setFindNote(null);
  };

  const syncCaret = () => {
    const el = textareaRef.current;
    if (el !== null) setCaret(el.selectionStart);
  };

  const showSource = view !== 'preview';
  const showPreview = view !== 'source';
  const workspaceClass =
    view === 'split'
      ? 'doc-editor__workspace doc-editor__workspace--split'
      : view === 'source'
        ? 'doc-editor__workspace doc-editor__workspace--source'
        : 'doc-editor__workspace doc-editor__workspace--preview';

  return (
    <div className="doc-editor">
      <div className="doc-editor__bar">
        <div className="doc-editor__view-switch" role="group" aria-label="Document view">
          {VIEW_OPTIONS.map((option) => (
            <button
              key={option.value}
              type="button"
              className={
                view === option.value
                  ? 'doc-editor__seg doc-editor__seg--active'
                  : 'doc-editor__seg'
              }
              aria-pressed={view === option.value}
              onClick={() => setView(option.value)}
            >
              {option.label}
            </button>
          ))}
        </div>

        {view !== 'preview' && !readOnly ? (
          <div className="doc-editor__tools" role="toolbar" aria-label="Markdown formatting">
            <select
              className="create-studio__select doc-editor__style-select"
              aria-label="Block style"
              value={blockStyle}
              onChange={(e) => applyBlockStyle(e.target.value as BlockStyle)}
              title="Change the block style of the current line or selected lines"
            >
              {BLOCK_STYLE_OPTIONS.map((option) => (
                <option key={option.value} value={option.value}>
                  {option.label}
                </option>
              ))}
            </select>
            <span className="doc-editor__tool-sep" aria-hidden="true" />
            <button
              type="button"
              className="doc-editor__tool"
              title="Bold (⌘/Ctrl+B)"
              aria-label="Bold"
              onClick={() =>
                applyTransform((source, start, end) =>
                  wrapInline(source, start, end, '**', 'bold text'),
                )
              }
            >
              <strong>B</strong>
            </button>
            <button
              type="button"
              className="doc-editor__tool"
              title="Italic (⌘/Ctrl+I)"
              aria-label="Italic"
              onClick={() =>
                applyTransform((source, start, end) =>
                  wrapInline(source, start, end, '*', 'italic text'),
                )
              }
            >
              <em>I</em>
            </button>
            <button
              type="button"
              className="doc-editor__tool"
              title="Strikethrough"
              aria-label="Strikethrough"
              onClick={() =>
                applyTransform((source, start, end) =>
                  wrapInline(source, start, end, '~~', 'struck text'),
                )
              }
            >
              <s>S</s>
            </button>
            <button
              type="button"
              className="doc-editor__tool"
              title="Inline code (⌘/Ctrl+E)"
              aria-label="Inline code"
              onClick={() =>
                applyTransform((source, start, end) =>
                  wrapInline(source, start, end, '`', 'code'),
                )
              }
            >
              {'</>'}
            </button>
            <button
              type="button"
              className="doc-editor__tool"
              title="Link (⌘/Ctrl+K)"
              aria-label="Insert link"
              onClick={() =>
                applyTransform((source, start, end) => insertMarkdownLink(source, start, end))
              }
            >
              Link
            </button>
            <span className="doc-editor__tool-sep" aria-hidden="true" />
            <button
              type="button"
              className="doc-editor__tool"
              title="Code block"
              aria-label="Insert code block"
              onClick={() =>
                applyTransform((source, start, end) => insertCodeBlock(source, start, end))
              }
            >
              Code block
            </button>
            <button
              type="button"
              className="doc-editor__tool"
              title="Table"
              aria-label="Insert table"
              onClick={() =>
                applyTransform((source, start, end) => insertTableSnippet(source, start, end))
              }
            >
              Table
            </button>
            <button
              type="button"
              className="doc-editor__tool"
              title="Horizontal rule"
              aria-label="Insert horizontal rule"
              onClick={() =>
                applyTransform((source, start, end) =>
                  insertHorizontalRule(source, start, end),
                )
              }
            >
              Rule
            </button>
          </div>
        ) : view === 'preview' ? (
          <p className="doc-editor__preview-note">Read-only preview. Switch to Source or Split to edit.</p>
        ) : null}

        <button
          type="button"
          className={findOpen ? 'doc-editor__tool doc-editor__tool--active' : 'doc-editor__tool'}
          aria-expanded={findOpen}
          title={readOnly ? 'Find (⌘/Ctrl+F)' : 'Find and replace (⌘/Ctrl+F)'}
          onClick={() => {
            if (findOpen) {
              closeFind();
            } else {
              setFindOpen(true);
              requestAnimationFrame(() => {
                findInputRef.current?.focus();
                findInputRef.current?.select();
              });
            }
          }}
        >
          {readOnly ? 'Find' : 'Find & replace'}
        </button>
      </div>

      {findOpen ? (
        <div
          className="doc-editor__find"
          role="search"
          aria-label={readOnly ? 'Find' : 'Find and replace'}
        >
          <label className="doc-editor__find-field">
            Find
            <input
              ref={findInputRef}
              className="create-studio__input"
              value={query}
              placeholder="Search text"
              onChange={(e) => {
                setQuery(e.target.value);
                setActiveMatch(-1);
                setFindNote(null);
              }}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  goToNextMatch(e.shiftKey ? -1 : 1);
                } else if (e.key === 'Escape') {
                  e.preventDefault();
                  closeFind();
                }
              }}
            />
          </label>
          {!readOnly ? (
            <label className="doc-editor__find-field">
              Replace
              <input
                className="create-studio__input"
                value={replacement}
                placeholder="Replacement text"
                onChange={(e) => setReplacement(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Escape') {
                    e.preventDefault();
                    closeFind();
                  }
                }}
              />
            </label>
          ) : null}
          <button
            type="button"
            className={
              caseSensitive ? 'doc-editor__tool doc-editor__tool--active' : 'doc-editor__tool'
            }
            aria-pressed={caseSensitive}
            title="Match letter case"
            onClick={() => setCaseSensitive((v) => !v)}
          >
            Aa
          </button>
          <span className="doc-editor__find-count" role="status">
            {query === ''
              ? 'Type to find'
              : matches.length === 0
                ? 'No matches'
                : `${activeMatch < 0 ? 1 : activeMatch + 1} of ${matches.length}`}
          </span>
          <button
            type="button"
            className="doc-editor__tool"
            disabled={matches.length === 0}
            title="Previous match (Shift+Enter in the Find box)"
            onClick={() => goToNextMatch(-1)}
          >
            Previous
          </button>
          <button
            type="button"
            className="doc-editor__tool"
            disabled={matches.length === 0}
            title="Next match (Enter in the Find box)"
            onClick={() => goToNextMatch(1)}
          >
            Next
          </button>
          {!readOnly ? (
            <>
              <button
                type="button"
                className="create-studio__btn create-studio__btn--small"
                disabled={matches.length === 0}
                onClick={replaceCurrent}
              >
                Replace
              </button>
              <button
                type="button"
                className="create-studio__btn create-studio__btn--small"
                disabled={matches.length === 0}
                onClick={replaceEverywhere}
              >
                Replace all
              </button>
            </>
          ) : null}
          <button type="button" className="doc-editor__tool" onClick={closeFind}>
            Close
          </button>
          {findNote !== null ? (
            <span className="doc-editor__find-note" role="status">
              {findNote}
            </span>
          ) : null}
        </div>
      ) : null}

      <div className={workspaceClass}>
        {showSource ? (
          <div className="doc-editor__pane doc-editor__pane--source">
            <div className="doc-editor__pane-label">Markdown source</div>
            <textarea
              ref={textareaRef}
              className={
                wordWrap
                  ? 'doc-editor__textarea'
                  : 'doc-editor__textarea doc-editor__textarea--nowrap'
              }
              style={{ fontSize: `${fontSize}px`, tabSize }}
              aria-label="Document Markdown source"
              value={text}
              readOnly={readOnly}
              placeholder={'# Start writing\n\nMarkdown text stays plain on disk.'}
              onChange={(e) => onSourceChange(e.target.value)}
              onKeyDown={onEditorKeyDown}
              onSelect={syncCaret}
              onClick={syncCaret}
              onKeyUp={syncCaret}
              spellCheck
            />
          </div>
        ) : null}

        {showPreview ? (
          <div className="doc-editor__pane doc-editor__pane--preview">
            <div className="doc-editor__pane-label">Preview</div>
            <div className="doc-editor__preview">
              <MarkdownPreview blocks={blocks} />
            </div>
          </div>
        ) : null}

        {showPreview && outline.length > 0 ? (
          <aside className="doc-editor__outline" aria-label="Document outline">
            <div className="doc-editor__pane-label">Outline</div>
            <nav>
              <ul className="doc-editor__outline-list">
                {outline.map((heading) => (
                  <li key={`${heading.blockIndex}-${heading.line}`}>
                    <button
                      type="button"
                      className={`doc-editor__outline-item doc-editor__outline-item--h${heading.level}`}
                      title={`Jump to line ${heading.line}`}
                      onClick={() => {
                        setView((current) => (current === 'source' ? 'split' : current));
                        setPendingHeading(heading.blockIndex);
                      }}
                    >
                      {heading.text}
                    </button>
                  </li>
                ))}
              </ul>
            </nav>
            <p className="doc-editor__outline-hint">Headings come from #, ##, and deeper lines.</p>
          </aside>
        ) : null}
      </div>

      <div className="doc-editor__footer">
        <span className="doc-editor__stats">
          {stats.headings} {stats.headings === 1 ? 'heading' : 'headings'} · {stats.lines}{' '}
          {stats.lines === 1 ? 'line' : 'lines'} · {stats.characters}{' '}
          {stats.characters === 1 ? 'character' : 'characters'}
        </span>
        <span className="doc-editor__hint">
          The file stays Markdown. Preview, outline, and themes never change the saved text;
          unsupported Markdown stays as readable source.
        </span>
      </div>
    </div>
  );
}
