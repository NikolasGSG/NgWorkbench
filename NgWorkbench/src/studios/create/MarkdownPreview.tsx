import { Fragment, type ReactNode } from 'react';
import {
  isSafeLinkUrl,
  parseInline,
  type InlineToken,
  type MarkdownBlock,
} from './markdown-model';

interface MarkdownPreviewProps {
  blocks: MarkdownBlock[];
}

export function headingElementId(blockIndex: number): string {
  return `md-preview-heading-${blockIndex}`;
}

function renderInlineTokens(tokens: InlineToken[]): ReactNode {
  return tokens.map((token, i) => {
    switch (token.type) {
      case 'text':
        return <Fragment key={i}>{token.text}</Fragment>;
      case 'code':
        return (
          <code key={i} className="md-inline-code">
            {token.text}
          </code>
        );
      case 'strong':
        return <strong key={i}>{renderInlineTokens(token.children)}</strong>;
      case 'em':
        return <em key={i}>{renderInlineTokens(token.children)}</em>;
      case 'del':
        return <del key={i}>{renderInlineTokens(token.children)}</del>;
      case 'link': {
        const safe = isSafeLinkUrl(token.url);
        return (
          <span
            key={i}
            className={safe ? 'md-link' : 'md-link md-link--unsafe'}
            title={safe ? `Link: ${token.url}` : `Link not opened from the preview: ${token.url}`}
          >
            {token.text}
            {safe ? (
              <span className="md-link__arrow" aria-hidden="true">
                {' '}
                ↗
              </span>
            ) : (
              <span className="md-link__blocked"> (unsupported link)</span>
            )}
          </span>
        );
      }
    }
  });
}

function renderInline(text: string): ReactNode {
  return renderInlineTokens(parseInline(text));
}

/// Safe rendered preview of parsed Markdown blocks. It builds React elements
/// only — no HTML string is injected, raw HTML stays visible as text, links
/// are labels (not navigations), remote images are never loaded, and the
/// source file is untouched.
export function MarkdownPreview({ blocks }: MarkdownPreviewProps) {
  if (blocks.length === 0) {
    return (
      <p className="md-preview__empty">
        Nothing to preview yet. Start typing in the source, or add a heading to
        build the outline.
      </p>
    );
  }

  return (
    <div className="md-preview">
      {blocks.map((block, index) => {
        switch (block.type) {
          case 'heading': {
            const Tag = `h${block.level}` as
              | 'h1'
              | 'h2'
              | 'h3'
              | 'h4'
              | 'h5'
              | 'h6';
            return (
              <Tag
                key={index}
                id={headingElementId(index)}
                className={`md-heading md-heading--${block.level}`}
              >
                {block.text === '' ? <span className="md-heading__empty">Untitled heading</span> : renderInline(block.text)}
              </Tag>
            );
          }
          case 'paragraph':
            return (
              <p key={index} className="md-paragraph">
                {renderInline(block.text)}
              </p>
            );
          case 'list': {
            const ListTag = block.ordered ? 'ol' : 'ul';
            return (
              <ListTag
                key={index}
                className={block.ordered ? 'md-list md-list--ordered' : 'md-list'}
                start={block.ordered ? block.start : undefined}
              >
                {block.items.map((item, itemIndex) => (
                  <li
                    key={itemIndex}
                    className={item.checked !== null ? 'md-list__item md-task' : 'md-list__item'}
                  >
                    {item.checked !== null ? (
                      <span
                        className={
                          item.checked ? 'md-task__box md-task__box--done' : 'md-task__box'
                        }
                        aria-hidden="true"
                      >
                        {item.checked ? '☑' : '☐'}
                      </span>
                    ) : null}
                    <span>{renderInline(item.text)}</span>
                  </li>
                ))}
              </ListTag>
            );
          }
          case 'quote':
            return (
              <blockquote key={index} className="md-quote">
                {renderInline(block.text)}
              </blockquote>
            );
          case 'code':
            return (
              <div key={index} className="md-code-block">
                <div className="md-code-block__lang">{block.language === '' ? 'code' : block.language}</div>
                <pre className="md-code-block__pre">
                  <code>{block.text}</code>
                </pre>
              </div>
            );
          case 'rule':
            return <hr key={index} className="md-rule" />;
          case 'table':
            return (
              <div key={index} className="md-table-wrap">
                <table className="md-table">
                  <thead>
                    <tr>
                      {block.header.map((cell, c) => (
                        <th key={c} style={block.align[c] ? { textAlign: block.align[c] ?? undefined } : undefined}>
                          {renderInline(cell)}
                        </th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {block.rows.map((row, r) => (
                      <tr key={r}>
                        {row.map((cell, c) => (
                          <td key={c} style={block.align[c] ? { textAlign: block.align[c] ?? undefined } : undefined}>
                            {renderInline(cell)}
                          </td>
                        ))}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            );
        }
      })}
    </div>
  );
}
