import {
  forwardRef,
  useEffect,
  useImperativeHandle,
  useRef,
} from 'react';
import {
  Compartment,
  EditorState,
  type Extension,
} from '@codemirror/state';
import {
  EditorView,
  GutterMarker,
  crosshairCursor,
  drawSelection,
  gutter,
  highlightActiveLine,
  highlightActiveLineGutter,
  keymap,
  lineNumbers,
  rectangularSelection,
} from '@codemirror/view';
import {
  defaultKeymap,
  history,
  historyKeymap,
  indentWithTab,
} from '@codemirror/commands';
import {
  bracketMatching,
  foldGutter,
  foldKeymap,
  indentOnInput,
  indentUnit,
} from '@codemirror/language';
import {
  highlightSelectionMatches,
  selectNextOccurrence,
} from '@codemirror/search';
import {
  closeBrackets,
  closeBracketsKeymap,
  snippet,
} from '@codemirror/autocomplete';
import { lintGutter, setDiagnostics } from '@codemirror/lint';
import type { BlameLine, BuildEditorSettings } from '../../core-api/types';
import { formatBlameGutterLabel, formatBlameTooltip } from './code-blame';
import type { CodeDiagnostic } from './code-diagnostics';
import {
  buildCmDiagnostics,
  buildSyntaxHighlight,
  languageExtensionForPath,
  normalizeSnippetTemplate,
} from './code-cm-config';
import { lineColAt } from './code-tree';

export interface CodeEditorSelection {
  from: number;
  to: number;
  text: string;
  startLine: number;
  endLine: number;
  cursorCount: number;
}

export interface CodeEditorHandle {
  focus: () => void;
  getSelection: () => CodeEditorSelection | null;
  jumpToLine: (line1Based: number) => void;
  selectRange: (from: number, to: number) => void;
  replaceSelection: (code: string) => void;
  insertSnippet: (code: string) => void;
  addNextOccurrence: () => void;
  getView: () => EditorView | null;
}

interface CodeMirrorEditorProps {
  path: string;
  text: string;
  settings: BuildEditorSettings;
  wrap: boolean;
  locked: boolean;
  ariaLabel: string;
  blameByLine?: Map<number, BlameLine> | null;
  diagnostics?: readonly CodeDiagnostic[];
  extraExtensions?: readonly Extension[];
  onChangeText: (value: string) => void;
  onCursorChange?: (info: { line: number; col: number; offset: number; cursorCount: number }) => void;
  onSaveShortcut?: () => void;
  onFindShortcut?: () => void;
}

class BlameGutterMarker extends GutterMarker {
  readonly label: string;
  readonly tooltip: string;

  constructor(label: string, tooltip: string) {
    super();
    this.label = label;
    this.tooltip = tooltip;
  }

  override eq(other: GutterMarker): boolean {
    return (
      other instanceof BlameGutterMarker &&
      other.label === this.label &&
      other.tooltip === this.tooltip
    );
  }

  override toDOM(): HTMLElement {
    const el = document.createElement('span');
    el.className = 'cm-blame-marker';
    el.textContent = this.label;
    el.title = this.tooltip;
    return el;
  }
}

function buildBlameGutterExtension(blameByLine: Map<number, BlameLine> | null | undefined): Extension {
  if (!blameByLine || blameByLine.size === 0) return [];
  return gutter({
    class: 'cm-blame-gutter',
    lineMarker(view, line) {
      const lineNo = view.state.doc.lineAt(line.from).number;
      const entry = blameByLine.get(lineNo);
      if (!entry) return null;
      return new BlameGutterMarker(formatBlameGutterLabel(entry), formatBlameTooltip(entry));
    },
  });
}

/// CodeMirror 6 editor widget (BI-3): virtualized viewport, Lezer syntax
/// highlighting themed exclusively via Build Studio CSS tokens, folding
/// gutter, native multi-cursor + rectangular selection, aligned blame gutter,
/// `@codemirror/lint` diagnostics, and snippet tabstops.
export const CodeMirrorEditor = forwardRef<CodeEditorHandle, CodeMirrorEditorProps>(
  function CodeMirrorEditor(
    {
      path,
      text,
      settings,
      wrap,
      locked,
      ariaLabel,
      blameByLine,
      diagnostics,
      extraExtensions,
      onChangeText,
      onCursorChange,
      onSaveShortcut,
      onFindShortcut,
    },
    ref,
  ) {
    const hostRef = useRef<HTMLDivElement | null>(null);
    const viewRef = useRef<EditorView | null>(null);
    const applyingExternalRef = useRef(false);

    const callbacksRef = useRef({
      onChangeText,
      onCursorChange,
      onSaveShortcut,
      onFindShortcut,
    });
    callbacksRef.current = {
      onChangeText,
      onCursorChange,
      onSaveShortcut,
      onFindShortcut,
    };

    const compsRef = useRef({
      language: new Compartment(),
      wrap: new Compartment(),
      readOnly: new Compartment(),
      tabSize: new Compartment(),
      autoClose: new Compartment(),
      blame: new Compartment(),
      aria: new Compartment(),
      extra: new Compartment(),
    });

    // Mount EditorView once and reconfigure dynamically through compartments.
    useEffect(() => {
      const host = hostRef.current;
      if (!host) return;
      const comps = compsRef.current;

      const shortcutKeymap = keymap.of([
        {
          key: 'Mod-s',
          run: () => {
            callbacksRef.current.onSaveShortcut?.();
            return true;
          },
        },
        {
          key: 'Mod-f',
          run: () => {
            if (callbacksRef.current.onFindShortcut) {
              callbacksRef.current.onFindShortcut();
              return true;
            }
            return false;
          },
        },
        {
          key: 'Mod-d',
          run: selectNextOccurrence,
        },
      ]);

      const updateListener = EditorView.updateListener.of((update) => {
        if (update.docChanged && !applyingExternalRef.current) {
          callbacksRef.current.onChangeText(update.state.doc.toString());
        }
        if (update.selectionSet || update.docChanged) {
          const sel = update.state.selection;
          const head = sel.main.head;
          const line = update.state.doc.lineAt(head);
          callbacksRef.current.onCursorChange?.({
            line: line.number,
            col: head - line.from + 1,
            offset: head,
            cursorCount: sel.ranges.length,
          });
        }
      });

      const state = EditorState.create({
        doc: text,
        extensions: [
          EditorState.allowMultipleSelections.of(true),
          lineNumbers(),
          highlightActiveLineGutter(),
          highlightActiveLine(),
          foldGutter(),
          lintGutter(),
          history(),
          drawSelection(),
          rectangularSelection(),
          crosshairCursor(),
          indentOnInput(),
          bracketMatching(),
          highlightSelectionMatches(),
          buildSyntaxHighlight,
          shortcutKeymap,
          keymap.of([
            ...closeBracketsKeymap,
            ...defaultKeymap,
            ...historyKeymap,
            ...foldKeymap,
            indentWithTab,
          ]),
          comps.language.of(languageExtensionForPath(path)),
          comps.wrap.of(wrap ? EditorView.lineWrapping : []),
          comps.readOnly.of([
            EditorState.readOnly.of(locked),
            EditorView.editable.of(!locked),
          ]),
          comps.tabSize.of([
            EditorState.tabSize.of(settings.tab_size),
            indentUnit.of(' '.repeat(settings.tab_size)),
          ]),
          comps.autoClose.of(settings.auto_close ? closeBrackets() : []),
          comps.blame.of(buildBlameGutterExtension(blameByLine)),
          comps.aria.of(EditorView.contentAttributes.of({ 'aria-label': ariaLabel })),
          comps.extra.of(extraExtensions ? [...extraExtensions] : []),
          updateListener,
        ],
      });

      const view = new EditorView({ state, parent: host });
      viewRef.current = view;

      return () => {
        view.destroy();
        viewRef.current = null;
      };
      // Mount once; all prop changes sync through compartment effects below.
      // eslint-disable-next-line react-hooks/exhaustive-deps
    }, []);

    // Sync external text changes (load, reload, format-on-save, replace-all, discard).
    useEffect(() => {
      const view = viewRef.current;
      if (!view) return;
      const current = view.state.doc.toString();
      if (current === text) return;
      applyingExternalRef.current = true;
      try {
        const clampedHead = Math.min(view.state.selection.main.head, text.length);
        view.dispatch({
          changes: { from: 0, to: current.length, insert: text },
          selection: { anchor: clampedHead },
        });
      } finally {
        applyingExternalRef.current = false;
      }
    }, [text]);

    useEffect(() => {
      viewRef.current?.dispatch({
        effects: compsRef.current.language.reconfigure(languageExtensionForPath(path)),
      });
    }, [path]);

    useEffect(() => {
      viewRef.current?.dispatch({
        effects: compsRef.current.wrap.reconfigure(wrap ? EditorView.lineWrapping : []),
      });
    }, [wrap]);

    useEffect(() => {
      viewRef.current?.dispatch({
        effects: compsRef.current.readOnly.reconfigure([
          EditorState.readOnly.of(locked),
          EditorView.editable.of(!locked),
        ]),
      });
    }, [locked]);

    useEffect(() => {
      viewRef.current?.dispatch({
        effects: [
          compsRef.current.tabSize.reconfigure([
            EditorState.tabSize.of(settings.tab_size),
            indentUnit.of(' '.repeat(settings.tab_size)),
          ]),
          compsRef.current.autoClose.reconfigure(settings.auto_close ? closeBrackets() : []),
        ],
      });
    }, [settings.tab_size, settings.auto_close]);

    useEffect(() => {
      viewRef.current?.dispatch({
        effects: compsRef.current.blame.reconfigure(buildBlameGutterExtension(blameByLine)),
      });
    }, [blameByLine]);

    useEffect(() => {
      viewRef.current?.dispatch({
        effects: compsRef.current.aria.reconfigure(
          EditorView.contentAttributes.of({ 'aria-label': ariaLabel }),
        ),
      });
    }, [ariaLabel]);

    useEffect(() => {
      viewRef.current?.dispatch({
        effects: compsRef.current.extra.reconfigure(
          extraExtensions ? [...extraExtensions] : [],
        ),
      });
    }, [extraExtensions]);

    // Sync lint diagnostics (from Dev Commands and/or LSP) into CodeMirror lint.
    useEffect(() => {
      const view = viewRef.current;
      if (!view) return;
      const docText = view.state.doc.toString();
      const mapped = buildCmDiagnostics(docText, diagnostics ?? []);
      view.dispatch(setDiagnostics(view.state, mapped));
    }, [diagnostics, text]);

    useImperativeHandle(
      ref,
      () => ({
        focus: () => {
          viewRef.current?.focus();
        },
        getSelection: () => {
          const view = viewRef.current;
          if (!view) return null;
          const doc = view.state.doc.toString();
          const main = view.state.selection.main;
          return {
            from: main.from,
            to: main.to,
            text: doc.slice(main.from, main.to),
            startLine: lineColAt(doc, main.from).line,
            endLine: lineColAt(doc, main.to).line,
            cursorCount: view.state.selection.ranges.length,
          };
        },
        jumpToLine: (line1Based: number) => {
          const view = viewRef.current;
          if (!view || !Number.isFinite(line1Based) || line1Based < 1) return;
          const clamped = Math.max(1, Math.min(Math.floor(line1Based), view.state.doc.lines));
          const pos = view.state.doc.line(clamped).from;
          view.dispatch({
            selection: { anchor: pos },
            effects: EditorView.scrollIntoView(pos, { y: 'center' }),
          });
          view.focus();
        },
        selectRange: (from: number, to: number) => {
          const view = viewRef.current;
          if (!view) return;
          const len = view.state.doc.length;
          const a = Math.max(0, Math.min(from, len));
          const b = Math.max(a, Math.min(to, len));
          view.dispatch({
            selection: { anchor: a, head: b },
            effects: EditorView.scrollIntoView(a, { y: 'center' }),
          });
          view.focus();
        },
        replaceSelection: (code: string) => {
          const view = viewRef.current;
          if (!view || view.state.readOnly) return;
          const main = view.state.selection.main;
          view.dispatch({
            changes: { from: main.from, to: main.to, insert: code },
            selection: { anchor: main.from + code.length },
            effects: EditorView.scrollIntoView(main.from + code.length, { y: 'nearest' }),
          });
          view.focus();
        },
        insertSnippet: (code: string) => {
          const view = viewRef.current;
          if (!view || view.state.readOnly) return;
          const main = view.state.selection.main;
          const apply = snippet(normalizeSnippetTemplate(code));
          apply(view, null, main.from, main.to);
          view.focus();
        },
        addNextOccurrence: () => {
          const view = viewRef.current;
          if (!view || view.state.readOnly) return;
          selectNextOccurrence(view);
          view.focus();
        },
        getView: () => viewRef.current,
      }),
      [],
    );

    return (
      <div
        ref={hostRef}
        className={`code-editor code-editor--cm code-editor--font-${settings.font_size} code-editor--tab-${settings.tab_size}`}
      />
    );
  },
);
