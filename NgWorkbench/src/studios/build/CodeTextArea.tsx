import { useMemo, useRef, type KeyboardEvent, type RefObject } from 'react';
import type { BlameLine, BuildEditorSettings } from '../../core-api/types';
import { formatBlameGutterLabel, formatBlameTooltip } from './code-blame';
import type { DiagnosticSeverity } from './code-diagnostics';
import {
  isLargeForHighlight,
  matchingBracket,
  occurrenceRanges,
  segmentsWithRanges,
  tokenizeCode,
  type TextRange,
} from './code-tokenize';

export const MAX_GUTTER_LINES = 10000;

interface CodeTextAreaProps {
  text: string;
  settings: BuildEditorSettings;
  wrap: boolean;
  locked: boolean;
  ariaLabel: string;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
  cursorOffset: number;
  onCursorOffset: (offset: number) => void;
  onChangeText: (value: string, el: HTMLTextAreaElement) => void;
  onKeyDown?: (e: KeyboardEvent<HTMLTextAreaElement>) => void;
  /** Additional ranges to highlight in the overlay (multi-cursor extras). */
  extraRanges?: TextRange[];
  /** Optional per-line blame map (X7); renders a scroll-synced gutter. */
  blameByLine?: Map<number, BlameLine> | null;
  /** Optional per-line diagnostic severities (X10) for gutter markers. */
  diagnosticByLine?: Map<number, DiagnosticSeverity> | null;
  /** Optional diagnostic character ranges (X10) for squiggle underlines. */
  diagnosticRanges?: TextRange[];
  onMouseDown?: (e: import('react').MouseEvent<HTMLTextAreaElement>) => void;
  onMouseMove?: (e: import('react').MouseEvent<HTMLTextAreaElement>) => void;
  onMouseUp?: (e: import('react').MouseEvent<HTMLTextAreaElement>) => void;
}

/// Shared editor widget for the code surface (BN-5): line-number gutter,
/// syntax-highlight overlay with occurrence/bracket highlighting, and a
/// transparent-text textarea kept in metric lockstep with the overlay.
/// Very large files degrade to plain text (overlay off).
export function CodeTextArea({
  text,
  settings,
  wrap,
  locked,
  ariaLabel,
  textareaRef,
  cursorOffset,
  onCursorOffset,
  onChangeText,
  onKeyDown,
  extraRanges,
  blameByLine,
  diagnosticByLine,
  diagnosticRanges,
  onMouseDown,
  onMouseMove,
  onMouseUp,
}: CodeTextAreaProps) {
  const gutterRef = useRef<HTMLDivElement | null>(null);
  const blameRef = useRef<HTMLDivElement | null>(null);
  const highlightRef = useRef<HTMLPreElement | null>(null);

  const large = useMemo(() => isLargeForHighlight(text), [text]);
  const ranges = useMemo<TextRange[]>(() => {
    if (large) return [];
    const out = occurrenceRanges(text, cursorOffset);
    const pair = matchingBracket(text, cursorOffset);
    if (pair) {
      out.push({ start: pair.open, end: pair.open + 1 });
      out.push({ start: pair.close, end: pair.close + 1 });
    }
    if (extraRanges) out.push(...extraRanges);
    return out;
  }, [text, cursorOffset, large, extraRanges]);
  const segments = useMemo(
    () => (large ? [] : segmentsWithRanges(tokenizeCode(text), ranges, diagnosticRanges ?? [])),
    [text, ranges, diagnosticRanges, large],
  );

  const lines = text.split('\n');
  const gutterCount = Math.min(lines.length, MAX_GUTTER_LINES);

  const updateCursor = (el: HTMLTextAreaElement) => {
    onCursorOffset(el.selectionStart ?? 0);
  };

  return (
    <div className={`code-editor code-editor--font-${settings.font_size} code-editor--tab-${settings.tab_size}`}>
      {blameByLine ? (
        <div className="code-editor__blame" ref={blameRef} aria-label="Git blame gutter">
          {Array.from({ length: gutterCount }, (_, i) => {
            const entry = blameByLine.get(i + 1);
            return (
              <div key={i} title={entry ? formatBlameTooltip(entry) : undefined}>
                {entry ? formatBlameGutterLabel(entry) : '\u00a0'}
              </div>
            );
          })}
          {lines.length > MAX_GUTTER_LINES ? <div>…</div> : null}
        </div>
      ) : null}
      <div className="code-editor__gutter" ref={gutterRef} aria-hidden="true">
        {Array.from({ length: gutterCount }, (_, i) => {
          const sev = diagnosticByLine?.get(i + 1);
          const cls =
            sev === 'error'
              ? 'code-editor__gutter-line--error'
              : sev === 'warning'
                ? 'code-editor__gutter-line--warning'
                : undefined;
          return (
            <div key={i} className={cls} title={sev ? `Diagnostic (${sev})` : undefined}>
              {sev === 'error' ? '● ' : sev === 'warning' ? '▲ ' : ''}
              {i + 1}
            </div>
          );
        })}
        {lines.length > MAX_GUTTER_LINES ? <div>…</div> : null}
      </div>
      <div className="code-editor__stack">
        {!large ? (
          <pre
            ref={highlightRef}
            className={wrap ? 'code-editor__highlight code-editor__highlight--wrap' : 'code-editor__highlight'}
            aria-hidden="true"
          >
            {segments.map((seg, i) => (
              <span
                key={i}
                className={`code-token code-token--${seg.kind}${seg.highlighted ? ' code-token--highlight' : ''}${seg.diagnostic ? ' code-token--diag' : ''}`}
              >
                {seg.text}
              </span>
            ))}
            {'\n'}
          </pre>
        ) : null}
        <textarea
          ref={textareaRef}
          className={[
            'code-editor__textarea',
            wrap ? 'code-editor__textarea--wrap' : '',
            large ? '' : 'code-editor__textarea--overlay',
          ]
            .filter(Boolean)
            .join(' ')}
          value={text}
          spellCheck={false}
          readOnly={locked}
          aria-label={ariaLabel}
          onChange={(e) => {
            onChangeText(e.target.value, e.target);
            updateCursor(e.target);
          }}
          onClick={(e) => updateCursor(e.currentTarget)}
          onKeyUp={(e) => updateCursor(e.currentTarget)}
          onScroll={(e) => {
            if (gutterRef.current) gutterRef.current.scrollTop = e.currentTarget.scrollTop;
            if (blameRef.current) blameRef.current.scrollTop = e.currentTarget.scrollTop;
            if (highlightRef.current) {
              highlightRef.current.scrollTop = e.currentTarget.scrollTop;
              highlightRef.current.scrollLeft = e.currentTarget.scrollLeft;
            }
          }}
          onKeyDown={onKeyDown}
          onMouseDown={onMouseDown}
          onMouseMove={onMouseMove}
          onMouseUp={onMouseUp}
        />
      </div>
    </div>
  );
}
