import { describe, it, expect } from 'vitest';
import {
  AUTOSAVE_MAX_SECONDS,
  AUTOSAVE_MIN_SECONDS,
  DOCUMENT_FONT_SIZES,
  NUMBER_DISPLAY_OPTIONS,
  NUMBER_DISPLAY_VALUES,
  SPREADSHEET_FONT_SIZES,
  SLIDE_THEME_VALUES,
  TAB_SIZES,
  defaultEditorSettings,
  effectiveSaveText,
  formatDisplayNumber,
  formatSlideWordCount,
  numberDisplayLabel,
  parseStoredEditorSettings,
  serializeEditorSettings,
  slideWordLimitWarning,
  trimTrailingLineSpaces,
  validateEditorSettings,
  type CanvasSettings,
  type DocumentSettings,
  type SlidesSettings,
  type SpreadsheetSettings,
} from './editor-settings';
import { slideWordCount } from './slides-model';

describe('editor settings defaults', () => {
  it('match the documented values for each kind', () => {
    expect(defaultEditorSettings('document')).toEqual({
      wordWrap: true,
      fontSize: 14,
      tabSize: 2,
      autosaveSeconds: 15,
      trimTrailingSpaces: false,
    });
    expect(defaultEditorSettings('slides')).toEqual({
      theme: 'paper',
      wordLimit: 40,
      autosaveSeconds: 15,
    });
    expect(defaultEditorSettings('spreadsheet')).toEqual({
      fontSize: 13,
      autosaveSeconds: 15,
      numberDisplay: 'general',
      freezeHeader: false,
    });
    expect(defaultEditorSettings('canvas')).toEqual({
      autosaveSeconds: 15,
      snapDefault: true,
    });
  });

  it('expose the documented option lists', () => {
    expect(TAB_SIZES).toEqual([2, 4, 8]);
    expect(DOCUMENT_FONT_SIZES[0]).toBe(12);
    expect(DOCUMENT_FONT_SIZES[DOCUMENT_FONT_SIZES.length - 1]).toBe(24);
    expect(SPREADSHEET_FONT_SIZES[0]).toBe(12);
    expect(SPREADSHEET_FONT_SIZES[SPREADSHEET_FONT_SIZES.length - 1]).toBe(20);
    expect(SLIDE_THEME_VALUES).toEqual(['paper', 'forest', 'ink', 'sunset']);
    expect(NUMBER_DISPLAY_VALUES).toEqual([
      'general',
      'fixed0',
      'fixed1',
      'fixed2',
      'fixed3',
      'fixed4',
      'thousands',
      'percent',
    ]);
    expect(NUMBER_DISPLAY_OPTIONS).toHaveLength(8);
    expect(numberDisplayLabel('fixed2')).toBe('2 decimals');
    expect(numberDisplayLabel('percent')).toBe('Percent');
  });
});

describe('editor settings validation', () => {
  it('accepts the defaults and round-trips through JSON', () => {
    for (const kind of ['document', 'slides', 'spreadsheet', 'canvas'] as const) {
      const defaults = defaultEditorSettings(kind);
      const result = validateEditorSettings(kind, defaults);
      expect(result.ok).toBe(true);
      if (!result.ok) continue;
      expect(result.settings).toEqual(defaults);
      const json = serializeEditorSettings(result.settings);
      expect(parseStoredEditorSettings(kind, json)).toEqual({
        settings: defaults,
        invalidStored: false,
      });
      expect(parseStoredEditorSettings(kind, JSON.parse(json))).toEqual({
        settings: defaults,
        invalidStored: false,
      });
    }
  });

  it('accepts boundary values for every kind', () => {
    for (const fontSize of [12, 24]) {
      expect(
        validateEditorSettings('document', {
          ...defaultEditorSettings('document'),
          fontSize,
        }).ok,
      ).toBe(true);
    }
    for (const tabSize of [2, 4, 8]) {
      expect(
        validateEditorSettings('document', {
          ...defaultEditorSettings('document'),
          tabSize,
        }).ok,
      ).toBe(true);
    }
    for (const autosaveSeconds of [AUTOSAVE_MIN_SECONDS, AUTOSAVE_MAX_SECONDS]) {
      expect(
        validateEditorSettings('document', {
          ...defaultEditorSettings('document'),
          autosaveSeconds,
        }).ok,
      ).toBe(true);
      expect(
        validateEditorSettings('canvas', {
          ...defaultEditorSettings('canvas'),
          autosaveSeconds,
        }).ok,
      ).toBe(true);
    }
    for (const wordLimit of [10, 200]) {
      expect(
        validateEditorSettings('slides', {
          ...defaultEditorSettings('slides'),
          wordLimit,
        }).ok,
      ).toBe(true);
    }
    for (const theme of SLIDE_THEME_VALUES) {
      expect(
        validateEditorSettings('slides', { ...defaultEditorSettings('slides'), theme }).ok,
      ).toBe(true);
    }
    for (const fontSize of [12, 20]) {
      expect(
        validateEditorSettings('spreadsheet', {
          ...defaultEditorSettings('spreadsheet'),
          fontSize,
        }).ok,
      ).toBe(true);
    }
    for (const numberDisplay of NUMBER_DISPLAY_VALUES) {
      expect(
        validateEditorSettings('spreadsheet', {
          ...defaultEditorSettings('spreadsheet'),
          numberDisplay,
        }).ok,
      ).toBe(true);
    }
    expect(
      validateEditorSettings('canvas', {
        ...defaultEditorSettings('canvas'),
        snapDefault: false,
      }).ok,
    ).toBe(true);
  });

  it('rejects out-of-range values and unknown choices', () => {
    const base = defaultEditorSettings('document');
    for (const bad of [
      { ...base, fontSize: 11 },
      { ...base, fontSize: 25 },
      { ...base, tabSize: 3 },
      { ...base, autosaveSeconds: 4 },
      { ...base, autosaveSeconds: 301 },
    ]) {
      expect(validateEditorSettings('document', bad).ok).toBe(false);
    }
    const slideBase = defaultEditorSettings('slides');
    for (const bad of [
      { ...slideBase, wordLimit: 9 },
      { ...slideBase, wordLimit: 201 },
      { ...slideBase, theme: 'neon' },
      { ...slideBase, autosaveSeconds: 301 },
    ]) {
      expect(validateEditorSettings('slides', bad).ok).toBe(false);
    }
    const sheetBase = defaultEditorSettings('spreadsheet');
    for (const bad of [
      { ...sheetBase, fontSize: 11 },
      { ...sheetBase, fontSize: 21 },
      { ...sheetBase, numberDisplay: 'fixed5' },
      { ...sheetBase, autosaveSeconds: 4 },
    ]) {
      expect(validateEditorSettings('spreadsheet', bad).ok).toBe(false);
    }
    const canvasBase = defaultEditorSettings('canvas');
    expect(validateEditorSettings('canvas', { ...canvasBase, autosaveSeconds: 301 }).ok).toBe(false);
  });

  it('rejects unknown keys, missing keys, wrong types, and non-objects', () => {
    const base = defaultEditorSettings('document');
    expect(validateEditorSettings('document', { ...base, extra: true }).ok).toBe(false);
    expect(validateEditorSettings('document', { ...base, fontSize: '14' }).ok).toBe(false);
    expect(validateEditorSettings('document', { ...base, fontSize: 14.5 }).ok).toBe(false);
    expect(validateEditorSettings('document', { ...base, wordWrap: 'yes' }).ok).toBe(false);
    const missing = { ...base } as Record<string, unknown>;
    delete missing.tabSize;
    expect(validateEditorSettings('document', missing).ok).toBe(false);
    expect(validateEditorSettings('document', null).ok).toBe(false);
    expect(validateEditorSettings('document', []).ok).toBe(false);
    expect(validateEditorSettings('document', 'text').ok).toBe(false);
    expect(validateEditorSettings('canvas', { snapDefault: true }).ok).toBe(false);
  });

  it('gives a readable error message for the first bad field', () => {
    const result = validateEditorSettings('document', {
      ...defaultEditorSettings('document'),
      fontSize: 30,
    });
    expect(result.ok).toBe(false);
    if (!result.ok) expect(result.error).toContain('fontSize');
  });
});

describe('stored settings fallback', () => {
  it('uses defaults without a notice when nothing is stored', () => {
    for (const kind of ['document', 'slides', 'spreadsheet', 'canvas'] as const) {
      expect(parseStoredEditorSettings(kind, null)).toEqual({
        settings: defaultEditorSettings(kind),
        invalidStored: false,
      });
      expect(parseStoredEditorSettings(kind, undefined)).toEqual({
        settings: defaultEditorSettings(kind),
        invalidStored: false,
      });
    }
  });

  it('falls back to defaults with invalidStored for bad JSON or bad values', () => {
    const defaults = defaultEditorSettings('slides');
    for (const raw of [
      '',
      '{not json',
      'null',
      '[]',
      JSON.stringify({ theme: 'paper' }),
      JSON.stringify({ ...defaults, theme: 'neon' }),
      JSON.stringify({ ...defaults, wordLimit: 999 }),
      JSON.stringify({ ...defaults, extra: 1 }),
    ]) {
      expect(parseStoredEditorSettings('slides', raw)).toEqual({
        settings: defaults,
        invalidStored: true,
      });
    }
    expect(parseStoredEditorSettings('canvas', { snapDefault: 'yes' })).toEqual({
      settings: defaultEditorSettings('canvas'),
      invalidStored: true,
    });
  });
});

describe('number display formatting', () => {
  it('formats numeric values by the view-only mode', () => {
    expect(formatDisplayNumber(1234.5, 'general')).toBe('1234.5');
    expect(formatDisplayNumber(0.1 + 0.2, 'general')).toBe('0.3');
    expect(formatDisplayNumber(1234.5678, 'fixed0')).toBe('1235');
    expect(formatDisplayNumber(1234.5678, 'fixed2')).toBe('1234.57');
    expect(formatDisplayNumber(2, 'fixed3')).toBe('2.000');
    expect(formatDisplayNumber(-0.001, 'fixed2')).toBe('0.00');
    expect(formatDisplayNumber(1234567.89, 'thousands')).toBe('1,234,567.89');
    expect(formatDisplayNumber(-1234, 'thousands')).toBe('-1,234');
    expect(formatDisplayNumber(123, 'thousands')).toBe('123');
    expect(formatDisplayNumber(0.125, 'percent')).toBe('12.5%');
    expect(formatDisplayNumber(1, 'percent')).toBe('100%');
    expect(formatDisplayNumber(Number.POSITIVE_INFINITY, 'general')).toBe('#NUM!');
    expect(formatDisplayNumber(Number.NaN, 'percent')).toBe('#NUM!');
    expect(formatDisplayNumber(1e308, 'percent')).toBe('#NUM!');
    expect(formatDisplayNumber(-1e308, 'percent')).toBe('#NUM!');
    expect(formatDisplayNumber(1e306, 'percent')).toBe('1e+308%');
  });
});

describe('slides word limit helpers', () => {
  it('counts words in the title and bullets only', () => {
    expect(slideWordCount({ title: 'Quarter plan', bullets: ['one two', '  ', 'three'] })).toBe(5);
    expect(slideWordCount({ title: '  ', bullets: [] })).toBe(0);
    expect(slideWordCount({ title: 'One', bullets: ['a  b   c'] })).toBe(4);
    expect(slideWordCount({ title: 'ignored', bullets: [''] })).toBe(1);
  });

  it('formats the count and warns only when over the limit', () => {
    expect(formatSlideWordCount(12, 40)).toBe('12 / 40 words');
    expect(slideWordLimitWarning(40, 40)).toBeNull();
    expect(slideWordLimitWarning(12, 40)).toBeNull();
    expect(slideWordLimitWarning(41, 40)).toBe('Over limit by 1 word');
    expect(slideWordLimitWarning(43, 40)).toBe('Over limit by 3 words');
  });
});

describe('trim trailing spaces on save', () => {
  it('removes only trailing spaces and tabs at line ends', () => {
    expect(trimTrailingLineSpaces('a  \nb\t\nc   ')).toBe('a\nb\nc');
    expect(trimTrailingLineSpaces('  leading  kept  \n')).toBe('  leading  kept\n');
    expect(trimTrailingLineSpaces('a  \r\nb')).toBe('a\r\nb');
    expect(trimTrailingLineSpaces('')).toBe('');
  });

  it('applies only to Document when the option is on', () => {
    const docOff: DocumentSettings = { ...defaultEditorSettings('document') };
    const docOn: DocumentSettings = { ...docOff, trimTrailingSpaces: true };
    const slides: SlidesSettings = { ...defaultEditorSettings('slides') };
    const sheet: SpreadsheetSettings = { ...defaultEditorSettings('spreadsheet') };
    const canvas: CanvasSettings = { ...defaultEditorSettings('canvas') };
    expect(effectiveSaveText('document', 'a  \n', docOff)).toBe('a  \n');
    expect(effectiveSaveText('document', 'a  \n', docOn)).toBe('a\n');
    expect(effectiveSaveText('slides', 'a  \n', slides)).toBe('a  \n');
    expect(effectiveSaveText('spreadsheet', 'a  \n', sheet)).toBe('a  \n');
    expect(effectiveSaveText('canvas', 'a  \n', canvas)).toBe('a  \n');
  });
});
