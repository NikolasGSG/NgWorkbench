import { useMemo, type ReactNode } from 'react';
import {
  buildSandboxedSrcDoc,
  MAX_PREVIEW_BYTES,
  parseMarkdownBlocks,
  type InlineToken,
  type PreviewKind,
} from './code-preview';
import { utf8ByteLength } from './code-tree';

interface PreviewPaneProps {
  path: string;
  kind: PreviewKind;
  source: string;
  onClose: () => void;
}

function renderInline(tokens: InlineToken[]): ReactNode[] {
  return tokens.map((t, i) => {
    switch (t.kind) {
      case 'text':
        return <span key={i}>{t.text}</span>;
      case 'code':
        return (
          <code key={i} className="code-preview__inline-code">
            {t.text}
          </code>
        );
      case 'strong':
        return <strong key={i}>{t.text}</strong>;
      case 'em':
        return <em key={i}>{t.text}</em>;
      case 'link':
        return (
          <span key={i} className="code-preview__link" title={t.safe ? t.href : 'Unsafe link blocked'}>
            {t.label}
            {t.safe ? ` (${t.href})` : ''}
          </span>
        );
    }
  });
}

/// Sandboxed artifact preview pane (BN-7, X8).
/// - `.md`/`.markdown`: Build-owned minimal React renderer (never raw HTML).
/// - `.html`/`.htm`/`.svg`: `<iframe sandbox="" srcDoc={...} />` (scripts,
///   forms, popups, and same-origin access disabled).
export function PreviewPane({ path, kind, source, onClose }: PreviewPaneProps) {
  const bytes = useMemo(() => utf8ByteLength(source), [source]);
  const tooLarge = bytes > MAX_PREVIEW_BYTES;
  const blocks = useMemo(
    () => (kind === 'markdown' && !tooLarge ? parseMarkdownBlocks(source) : []),
    [kind, source, tooLarge],
  );
  const srcDoc = useMemo(
    () => (kind !== 'markdown' && !tooLarge ? buildSandboxedSrcDoc(kind, source) : ''),
    [kind, source, tooLarge],
  );

  return (
    <section className="code-preview" aria-label={`Preview of ${path}`}>
      <header className="code-preview__header">
        <span className="build-view__badge">Preview ({kind})</span>
        <span className="build-view__note">
          {kind === 'markdown'
            ? 'Read-only Markdown preview (no raw HTML).'
            : 'Sandboxed iframe (scripts, forms, and same-origin disabled).'}
        </span>
        <button type="button" className="build-view__btn" onClick={onClose}>
          Close preview
        </button>
      </header>
      {tooLarge ? (
        <p className="build-view__empty" role="status">
          Preview is disabled for files over {MAX_PREVIEW_BYTES} bytes (this file is {bytes} bytes).
        </p>
      ) : kind === 'markdown' ? (
        <div className="code-preview__md">
          {blocks.length === 0 ? (
            <p className="build-view__empty">Nothing to preview yet.</p>
          ) : (
            blocks.map((block, i) => {
              switch (block.kind) {
                case 'heading': {
                  const Tag = `h${block.level}` as 'h1' | 'h2' | 'h3' | 'h4' | 'h5' | 'h6';
                  return <Tag key={i}>{renderInline(block.tokens)}</Tag>;
                }
                case 'paragraph':
                  return <p key={i}>{renderInline(block.tokens)}</p>;
                case 'code':
                  return (
                    <pre key={i} className="code-preview__code">
                      <code>{block.code}</code>
                    </pre>
                  );
                case 'blockquote':
                  return <blockquote key={i}>{renderInline(block.tokens)}</blockquote>;
                case 'ul':
                  return (
                    <ul key={i}>
                      {block.items.map((item, j) => (
                        <li key={j}>{renderInline(item)}</li>
                      ))}
                    </ul>
                  );
                case 'ol':
                  return (
                    <ol key={i}>
                      {block.items.map((item, j) => (
                        <li key={j}>{renderInline(item)}</li>
                      ))}
                    </ol>
                  );
                case 'hr':
                  return <hr key={i} />;
              }
            })
          )}
        </div>
      ) : (
        <iframe
          className="code-preview__frame"
          sandbox=""
          srcDoc={srcDoc}
          title={`Sandboxed preview of ${path}`}
        />
      )}
    </section>
  );
}
