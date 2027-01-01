import type { AiAttachmentInput } from '../../core-api/types';
import type { DiagnosticItem } from './code-diagnostics';

/// Pure helpers for BN-9 AI chat formatting, explicit context chips, and
/// safe code-block extraction for preview-before-apply (never auto-saves).

export interface ExtractedCodeBlock {
  language: string;
  code: string;
}

export function extractCodeBlocks(markdown: string): ExtractedCodeBlock[] {
  const lines = markdown.replace(/\r\n?/g, '\n').split('\n');
  const blocks: ExtractedCodeBlock[] = [];
  let i = 0;
  while (i < lines.length) {
    const m = lines[i].trim().match(/^```(.*)$/);
    if (!m) {
      i += 1;
      continue;
    }
    const language = m[1].trim();
    const body: string[] = [];
    i += 1;
    while (i < lines.length && !lines[i].trim().startsWith('```')) {
      body.push(lines[i]);
      i += 1;
    }
    if (i < lines.length) i += 1;
    const code = body.join('\n');
    if (code.trim() !== '') {
      blocks.push({ language, code });
    }
  }
  return blocks;
}

export function formatAttachmentChipLabel(att: AiAttachmentInput): string {
  return `${att.label} (${att.content.length} chars)`;
}

export function totalAttachmentChars(attachments: readonly AiAttachmentInput[]): number {
  let sum = 0;
  for (const a of attachments) sum += a.content.length;
  return sum;
}

export function parseMessageAttachmentsJson(json: string): string[] {
  try {
    const parsed: unknown = JSON.parse(json);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter((x): x is string => typeof x === 'string');
  } catch {
    return [];
  }
}

export function formatDiagnosticsAttachment(path: string, items: readonly DiagnosticItem[]): AiAttachmentInput {
  const body = items
    .map((d) => `${d.path}:${d.line}${d.col !== null ? `:${d.col}` : ''} [${d.severity}] ${d.message}`)
    .join('\n');
  return {
    label: `diagnostics (${path}, ${items.length})`,
    content: body,
  };
}

export function buildExplainSelectionPrompt(path: string): string {
  return `Explain what the attached selection from ${path} does, including any edge cases or subtle behaviour.`;
}

export function buildFixDiagnosticsPrompt(path: string): string {
  return `Diagnose and suggest a minimal fix for the attached diagnostics in ${path}. Return updated code in a fenced code block so I can preview before applying.`;
}

export function buildRewriteSelectionPrompt(path: string): string {
  return `Refactor or improve the attached selection from ${path} while preserving its behaviour. Return only the replacement code in a fenced code block so I can preview before applying.`;
}
