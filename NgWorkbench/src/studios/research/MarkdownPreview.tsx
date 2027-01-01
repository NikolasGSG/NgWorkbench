import { createElement, type ReactNode } from 'react';
import { useWorkspace } from '../../workspace/context';
import type { Block, Inline } from './note-markdown';
import { parseInline, parseMarkdown } from './note-markdown';

function renderInlines(
  inlines: readonly Inline[],
  openInternal: (entityType: string, entityId: string) => void,
): ReactNode[] {
  return inlines.map((part, idx) => {
    switch (part.kind) {
      case 'text':
        return <span key={idx}>{part.text}</span>;
      case 'bold':
        return <strong key={idx}>{part.text}</strong>;
      case 'italic':
        return <em key={idx}>{part.text}</em>;
      case 'strike':
        return <s key={idx}>{part.text}</s>;
      case 'code':
        return <code key={idx}>{part.text}</code>;
      case 'link':
        if (part.internal !== null) {
          const target = part.internal;
          return (
            <button
              key={idx}
              type="button"
              className="research__inline-link"
              onClick={() => openInternal(target.entityType, target.entityId)}
            >
              {part.text}
            </button>
          );
        }
        // External links are shown as text labels; the preview never navigates.
        return (
          <span key={idx} title={part.href} className="research__external-link">
            {part.text}
          </span>
        );
    }
  });
}

/// Safe Markdown preview for research notes (U1): renders the pure block
/// model as React nodes (no raw HTML injection). Task checkboxes rewrite
/// the matching source line when interactive.
export function MarkdownPreview({
  text,
  interactive,
  onToggleTask,
}: {
  text: string;
  interactive: boolean;
  onToggleTask: (line: number) => void;
}) {
  const { openArtifact } = useWorkspace();
  const openInternal = (entityType: string, entityId: string) => {
    void openArtifact({ entity_type: entityType, entity_id: entityId });
  };
  const blocks: Block[] = parseMarkdown(text);

  if (blocks.length === 0) {
    return <p className="studio__placeholder">Nothing to preview yet.</p>;
  }

  return (
    <div className="research-preview" aria-label="Note preview">
      {blocks.map((block, idx) => {
        switch (block.kind) {
          case 'heading': {
            const tag = `h${Math.min(6, block.level + 1)}`;
            return createElement(tag, { key: idx }, renderInlines(block.inlines, openInternal));
          }
          case 'paragraph':
            return <p key={idx}>{renderInlines(block.inlines, openInternal)}</p>;
          case 'blockquote':
            return (
              <blockquote key={idx}>{renderInlines(block.inlines, openInternal)}</blockquote>
            );
          case 'code':
            return (
              <pre key={idx} className="research-preview__code">
                <code>{block.text}</code>
              </pre>
            );
          case 'hr':
            return <hr key={idx} />;
          case 'list': {
            const ListTag = block.ordered ? 'ol' : 'ul';
            return (
              <ListTag key={idx}>
                {block.items.map((item, itemIdx) => (
                  <li key={itemIdx}>
                    {item.task !== null ? (
                      <input
                        type="checkbox"
                        aria-label={item.task === 'done' ? 'Mark task not done' : 'Mark task done'}
                        checked={item.task === 'done'}
                        disabled={!interactive}
                        onChange={() => onToggleTask(item.line)}
                      />
                    ) : null}{' '}
                    {renderInlines(item.inlines, openInternal)}
                  </li>
                ))}
              </ListTag>
            );
          }
          case 'table':
            return (
              <table key={idx} className="research-preview__table">
                <thead>
                  <tr>
                    {block.header.map((cell, cellIdx) => (
                      <th key={cellIdx} scope="col">
                        {cell}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {block.rows.map((row, rowIdx) => (
                    <tr key={rowIdx}>
                      {row.map((cell, cellIdx) => (
                        <td key={cellIdx}>{renderInlines(parseInline(cell), openInternal)}</td>
                      ))}
                    </tr>
                  ))}
                </tbody>
              </table>
            );
        }
      })}
    </div>
  );
}
