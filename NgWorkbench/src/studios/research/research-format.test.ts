import { describe, expect, it } from 'vitest';
import {
  bibtexCitation,
  buildSynthesisMarkdown,
  caretLineCol,
  citationInStyle,
  diffLines,
  findDuplicatePairs,
  parseNotesFilter,
  parseSourcesFilter,
  collisionFreePath,
  countWords,
  defaultNotePath,
  defaultReadingNotePath,
  dedupeTagNames,
  fileStatus,
  missingSourceReasons,
  parseTagsInput,
  parseYearInput,
  plainCitation,
  slugify,
  sourceStatusLabel,
  sourceTypeLabel,
  trimmedTitle,
  utf8ByteLength,
  validateTagName,
  validateTitle,
  validateYearInput,
} from './research-format';
import type { ResearchSource } from '../../core-api/types';

describe('slugify and paths', () => {
  it('slugifies like the Rust rules', () => {
    expect(slugify('  Héllo,  World! ')).toBe('héllo-world');
    expect(slugify('!!!')).toBe('untitled');
    expect(slugify('a'.repeat(60))).toHaveLength(48);
    expect(defaultNotePath('My Note')).toBe('notes/my-note.md');
    expect(defaultReadingNotePath('My Note')).toBe('notes/my-note-reading.md');
  });

  it('finds collision-free paths', () => {
    const taken = new Set(['notes/a.md', 'notes/a-2.md']);
    expect(collisionFreePath('notes/a.md', (c) => taken.has(c))).toBe('notes/a-3.md');
    expect(collisionFreePath('notes/b.md', (c) => taken.has(c))).toBe('notes/b.md');
  });
});

describe('validation', () => {
  it('validates titles and tags', () => {
    expect(validateTitle('  ')).not.toBeNull();
    expect(validateTitle('x'.repeat(121))).not.toBeNull();
    expect(trimmedTitle('  Hello  ')).toBe('Hello');
    expect(validateTagName('ok')).toBeNull();
    expect(validateTagName('   ')).not.toBeNull();
    expect(validateTagName('x'.repeat(49))).not.toBeNull();
  });

  it('deduplicates tags case-insensitively keeping first casing', () => {
    expect(dedupeTagNames([' Rust ', 'rust', 'Math', 'MATH'])).toEqual(['Rust', 'Math']);
    expect(parseTagsInput('a, b\nA,, c ')).toEqual(['a', 'b', 'c']);
  });

  it('validates year input', () => {
    expect(validateYearInput('')).toBeNull();
    expect(validateYearInput('2024')).toBeNull();
    expect(validateYearInput('10000')).not.toBeNull();
    expect(validateYearInput('-1')).not.toBeNull();
    expect(validateYearInput('abc')).not.toBeNull();
    expect(parseYearInput('2024')).toBe(2024);
    expect(parseYearInput('')).toBeNull();
  });
});

describe('editor status helpers', () => {
  it('computes caret line/col, words, and utf8 bytes', () => {
    expect(caretLineCol('ab\ncd\nef', 0)).toEqual({ line: 1, col: 1 });
    expect(caretLineCol('ab\ncd\nef', 4)).toEqual({ line: 2, col: 2 });
    expect(caretLineCol('ab\ncd', 5)).toEqual({ line: 2, col: 3 });
    expect(countWords('')).toBe(0);
    expect(countWords(' one  two\nthree ')).toBe(3);
    expect(utf8ByteLength('héllo')).toBe(6);
  });

  it('classifies note file status', () => {
    expect(fileStatus({ exists: false, size_bytes: null })).toBe('Missing');
    expect(fileStatus({ exists: true, size_bytes: 10 })).toBe('On disk');
    expect(fileStatus({ exists: true, size_bytes: 3 * 1024 * 1024 })).toBe('Too large');
  });
});

describe('source labels and citations', () => {
  const base = {
    title: 'Example Study',
    authors: 'Doe, J.',
    year: 2024,
    source_type: 'paper' as const,
    url: 'https://example.invalid/study',
    doi: '10.0000/example.1',
    publisher: 'ACME',
  };

  it('labels types and statuses', () => {
    expect(sourceTypeLabel('paper')).toBe('Paper');
    expect(sourceTypeLabel('unknown')).toBe('unknown');
    expect(sourceStatusLabel('to_read')).toBe('To read');
  });

  it('builds plain citations omitting missing parts', () => {
    expect(plainCitation(base)).toBe(
      'Doe, J. (2024). Example Study. ACME. https://example.invalid/study',
    );
    expect(plainCitation({ ...base, year: null, publisher: '', url: '' })).toBe(
      'Doe, J. Example Study',
    );
    expect(plainCitation({ ...base, authors: '', year: null, publisher: '', url: '' })).toBe(
      'Example Study',
    );
  });

  it('builds brace-safe BibTeX with a stable key', () => {
    const bib = bibtexCitation({ ...base, title: 'A {Braced} Title' });
    expect(bib).toContain('@article{doe2024,');
    expect(bib).toContain('author = {Doe, J.}');
    expect(bib).toContain('title = {A Braced Title}');
    expect(bib).toContain('doi = {10.0000/example.1}');
    const anon = bibtexCitation({ ...base, authors: '', year: null });
    expect(anon).toContain('@article{anonnd,');
    expect(anon).not.toContain('author =');
  });

  it('diffs lines with a too-large fallback', () => {
    expect(diffLines('a\nb\nc', 'a\nx\nc\nd')).toEqual({
      tooLarge: false,
      added: ['x', 'd'],
      removed: ['b'],
      unchanged: 2,
    });
    expect(diffLines('same', 'same')).toEqual({ tooLarge: false, added: [], removed: [], unchanged: 1 });
    const big = 'x\n'.repeat(2000);
    expect(diffLines(big, big).tooLarge).toBe(true);
  });

  it('reports missing source details', () => {
    const source: ResearchSource = {
      id: 's1',
      project_id: 'p1',
      title: 'Thin',
      authors: '',
      year: null,
      source_type: 'web',
      url: '',
      doi: '',
      publisher: '',
      status: 'to_read',
      reading_note_id: null,
      created_at: 0,
      updated_at: 0,
      deleted_at: null,
      revision: 0,
    };
    expect(missingSourceReasons(source)).toEqual(['no authors', 'no year', 'no URL or DOI']);
  });

  it('formats APA, MLA, and Chicago citations', () => {
    expect(citationInStyle(base, 'apa')).toBe(
      'Doe, J. (2024). Example Study. ACME. https://doi.org/10.0000/example.1',
    );
    expect(citationInStyle(base, 'mla')).toBe(
      'Doe, J. "Example Study." ACME, 2024, https://doi.org/10.0000/example.1.',
    );
    expect(citationInStyle(base, 'chicago')).toBe(
      'Doe, J. 2024. Example Study. ACME. https://doi.org/10.0000/example.1.',
    );
    expect(citationInStyle({ ...base, authors: '', year: null, doi: '', publisher: '' }, 'apa')).toBe(
      'Example Study. https://example.invalid/study',
    );
    expect(citationInStyle(base, 'plain')).toBe(plainCitation(base));
  });

  it('parses saved-view filters defensively', () => {
    expect(parseNotesFilter('{"tagId":"t1","text":"abc"}')).toEqual({ tagId: 't1', text: 'abc' });
    expect(parseNotesFilter('not json')).toEqual({ tagId: '', text: '' });
    expect(parseSourcesFilter('{"status":"reading","type":"paper","text":"q"}')).toEqual({
      status: 'reading',
      type: 'paper',
      text: 'q',
    });
    expect(parseSourcesFilter('{"status":"bogus","type":"nope"}')).toEqual({
      status: '',
      type: '',
      text: '',
    });
  });

  it('finds duplicate source pairs by DOI and by title+year', () => {
    const mk = (id: string, title: string, doi: string, year: number | null): ResearchSource => ({
      id,
      project_id: 'p1',
      title,
      authors: '',
      year,
      source_type: 'paper',
      url: '',
      doi,
      publisher: '',
      status: 'to_read',
      reading_note_id: null,
      created_at: 0,
      updated_at: 0,
      deleted_at: null,
      revision: 0,
    });
    const pairs = findDuplicatePairs([
      mk('a', 'Same Title', '10.1/X', 2020),
      mk('b', 'Other', 'https://doi.org/10.1/x', 2021),
      mk('c', 'same title!', '', 2020),
      mk('d', 'Unique', '', 2022),
    ]);
    expect(pairs).toEqual([
      { keepId: 'a', dropId: 'b', reason: 'same DOI 10.1/x' },
      { keepId: 'a', dropId: 'c', reason: 'same title and year (2020)' },
    ]);
  });

  it('assembles synthesis markdown with ngw links', () => {
    const md = buildSynthesisMarkdown('Big Question', [
      { noteId: 'n1', title: 'First', headings: ['Alpha'], snippet: 'First paragraph.' },
      { noteId: 'n2', title: 'Second', headings: [], snippet: '' },
    ]);
    expect(md).toContain('# Synthesis: Big Question');
    expect(md).toContain('## [First](ngw://note/n1)');
    expect(md).toContain('First paragraph.');
    expect(md).toContain('- Alpha');
    expect(md).toContain('## My synthesis');
    expect(buildSynthesisMarkdown('Empty', [])).toContain('No linked notes');
  });
});
