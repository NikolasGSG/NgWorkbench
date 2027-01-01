/// Pure per-editor settings rules for the Create studio (E2, C5). Mirrors the
/// Rust rules in src-tauri/src/core/editor_settings.rs: defaults, ranges,
/// strict validation, and JSON parse/serialize. No React, no IPC.
import type { ContainerKind } from '../../core-api/types';
import { formatFormulaNumber } from './formula-model';
import { DEFAULT_SLIDE_THEME, SLIDE_THEMES, type SlideThemeId } from './slides-model';

export type NumberDisplay =
  | 'general'
  | 'fixed0'
  | 'fixed1'
  | 'fixed2'
  | 'fixed3'
  | 'fixed4'
  | 'thousands'
  | 'percent';

export interface DocumentSettings {
  wordWrap: boolean;
  fontSize: number;
  tabSize: number;
  autosaveSeconds: number;
  trimTrailingSpaces: boolean;
}

export interface SlidesSettings {
  theme: SlideThemeId;
  wordLimit: number;
  autosaveSeconds: number;
}

export interface SpreadsheetSettings {
  fontSize: number;
  autosaveSeconds: number;
  numberDisplay: NumberDisplay;
  freezeHeader: boolean;
}

export interface CanvasSettings {
  autosaveSeconds: number;
  snapDefault: boolean;
}

export interface EditorSettingsMap {
  document: DocumentSettings;
  slides: SlidesSettings;
  spreadsheet: SpreadsheetSettings;
  canvas: CanvasSettings;
}

/// Union of all per-kind settings objects.
export type EditorSettings = EditorSettingsMap[ContainerKind];

/// Wire shape returned by `get_editor_settings` / `set_editor_settings`.
export interface EditorSettingsPayload {
  kind: ContainerKind;
  settings: unknown;
  invalidStored: boolean;
}

export const AUTOSAVE_MIN_SECONDS = 5;
export const AUTOSAVE_MAX_SECONDS = 300;
export const DOCUMENT_FONT_MIN = 12;
export const DOCUMENT_FONT_MAX = 24;
export const SPREADSHEET_FONT_MIN = 12;
export const SPREADSHEET_FONT_MAX = 20;
export const SLIDE_WORD_LIMIT_MIN = 10;
export const SLIDE_WORD_LIMIT_MAX = 200;
export const TAB_SIZES: readonly number[] = [2, 4, 8];

export const DOCUMENT_FONT_SIZES: readonly number[] = Array.from(
  { length: DOCUMENT_FONT_MAX - DOCUMENT_FONT_MIN + 1 },
  (_, index) => DOCUMENT_FONT_MIN + index,
);
export const SPREADSHEET_FONT_SIZES: readonly number[] = Array.from(
  { length: SPREADSHEET_FONT_MAX - SPREADSHEET_FONT_MIN + 1 },
  (_, index) => SPREADSHEET_FONT_MIN + index,
);

export const NUMBER_DISPLAY_OPTIONS: ReadonlyArray<{ value: NumberDisplay; label: string }> = [
  { value: 'general', label: 'General' },
  { value: 'fixed0', label: '0 decimals' },
  { value: 'fixed1', label: '1 decimal' },
  { value: 'fixed2', label: '2 decimals' },
  { value: 'fixed3', label: '3 decimals' },
  { value: 'fixed4', label: '4 decimals' },
  { value: 'thousands', label: 'Thousands separators' },
  { value: 'percent', label: 'Percent' },
];

export const NUMBER_DISPLAY_VALUES: readonly NumberDisplay[] = NUMBER_DISPLAY_OPTIONS.map(
  (option) => option.value,
);

export const SLIDE_THEME_VALUES: readonly SlideThemeId[] = SLIDE_THEMES.map((theme) => theme.id);

/// Documented defaults for one editor kind.
export function defaultEditorSettings<K extends ContainerKind>(
  kind: K,
): EditorSettingsMap[K] {
  switch (kind) {
    case 'document':
      return {
        wordWrap: true,
        fontSize: 14,
        tabSize: 2,
        autosaveSeconds: 15,
        trimTrailingSpaces: false,
      } as EditorSettingsMap[K];
    case 'slides':
      return {
        theme: DEFAULT_SLIDE_THEME,
        wordLimit: 40,
        autosaveSeconds: 15,
      } as EditorSettingsMap[K];
    case 'spreadsheet':
      return {
        fontSize: 13,
        autosaveSeconds: 15,
        numberDisplay: 'general',
        freezeHeader: false,
      } as EditorSettingsMap[K];
    case 'canvas':
      return {
        autosaveSeconds: 15,
        snapDefault: true,
      } as EditorSettingsMap[K];
  }
}

export type EditorSettingsValidation =
  | { ok: true; settings: EditorSettings }
  | { ok: false; error: string };

type Dict = Record<string, unknown>;

function invalid(error: string): EditorSettingsValidation {
  return { ok: false, error };
}

function isRecord(value: unknown): value is Dict {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function unknownKey(value: Dict, allowed: readonly string[]): string | null {
  for (const key of Object.keys(value)) {
    if (!allowed.includes(key)) return `Unknown setting: ${key}.`;
  }
  return null;
}

function checkBoolean(value: unknown, field: string): boolean | string {
  if (typeof value !== 'boolean') return `${field} must be true or false.`;
  return value;
}

function checkWhole(value: unknown, field: string, min: number, max: number): number | string {
  if (typeof value !== 'number' || !Number.isInteger(value) || value < min || value > max) {
    return `${field} must be a whole number between ${min} and ${max}.`;
  }
  return value;
}

function checkChoice<T extends string>(
  value: unknown,
  field: string,
  allowed: readonly T[],
): T | string {
  if (typeof value !== 'string' || !(allowed as readonly string[]).includes(value)) {
    return `${field} must be one of: ${allowed.join(', ')}.`;
  }
  return value as T;
}

function validateDocument(value: Dict): EditorSettingsValidation {
  const unknown = unknownKey(value, [
    'wordWrap',
    'fontSize',
    'tabSize',
    'autosaveSeconds',
    'trimTrailingSpaces',
  ]);
  if (unknown !== null) return invalid(unknown);
  const wordWrap = checkBoolean(value.wordWrap, 'wordWrap');
  if (typeof wordWrap === 'string') return invalid(wordWrap);
  const fontSize = checkWhole(value.fontSize, 'fontSize', DOCUMENT_FONT_MIN, DOCUMENT_FONT_MAX);
  if (typeof fontSize === 'string') return invalid(fontSize);
  if (
    typeof value.tabSize !== 'number' ||
    !TAB_SIZES.includes(value.tabSize)
  ) {
    return invalid('tabSize must be 2, 4, or 8.');
  }
  const tabSize = value.tabSize;
  const autosaveSeconds = checkWhole(
    value.autosaveSeconds,
    'autosaveSeconds',
    AUTOSAVE_MIN_SECONDS,
    AUTOSAVE_MAX_SECONDS,
  );
  if (typeof autosaveSeconds === 'string') return invalid(autosaveSeconds);
  const trimTrailingSpaces = checkBoolean(value.trimTrailingSpaces, 'trimTrailingSpaces');
  if (typeof trimTrailingSpaces === 'string') return invalid(trimTrailingSpaces);
  return {
    ok: true,
    settings: { wordWrap, fontSize, tabSize, autosaveSeconds, trimTrailingSpaces },
  };
}

function validateSlides(value: Dict): EditorSettingsValidation {
  const unknown = unknownKey(value, ['theme', 'wordLimit', 'autosaveSeconds']);
  if (unknown !== null) return invalid(unknown);
  const theme = checkChoice(value.theme, 'theme', SLIDE_THEME_VALUES);
  if (typeof theme === 'string' && !SLIDE_THEME_VALUES.includes(theme as SlideThemeId)) {
    return invalid(theme);
  }
  if (typeof theme !== 'string') return invalid(theme);
  const wordLimit = checkWhole(
    value.wordLimit,
    'wordLimit',
    SLIDE_WORD_LIMIT_MIN,
    SLIDE_WORD_LIMIT_MAX,
  );
  if (typeof wordLimit === 'string') return invalid(wordLimit);
  const autosaveSeconds = checkWhole(
    value.autosaveSeconds,
    'autosaveSeconds',
    AUTOSAVE_MIN_SECONDS,
    AUTOSAVE_MAX_SECONDS,
  );
  if (typeof autosaveSeconds === 'string') return invalid(autosaveSeconds);
  return {
    ok: true,
    settings: { theme: theme as SlideThemeId, wordLimit, autosaveSeconds },
  };
}

function validateSpreadsheet(value: Dict): EditorSettingsValidation {
  const unknown = unknownKey(value, [
    'fontSize',
    'autosaveSeconds',
    'numberDisplay',
    'freezeHeader',
  ]);
  if (unknown !== null) return invalid(unknown);
  const fontSize = checkWhole(
    value.fontSize,
    'fontSize',
    SPREADSHEET_FONT_MIN,
    SPREADSHEET_FONT_MAX,
  );
  if (typeof fontSize === 'string') return invalid(fontSize);
  const autosaveSeconds = checkWhole(
    value.autosaveSeconds,
    'autosaveSeconds',
    AUTOSAVE_MIN_SECONDS,
    AUTOSAVE_MAX_SECONDS,
  );
  if (typeof autosaveSeconds === 'string') return invalid(autosaveSeconds);
  const numberDisplay = checkChoice(value.numberDisplay, 'numberDisplay', NUMBER_DISPLAY_VALUES);
  if (typeof numberDisplay === 'string' && !NUMBER_DISPLAY_VALUES.includes(numberDisplay as NumberDisplay)) {
    return invalid(numberDisplay);
  }
  if (typeof numberDisplay !== 'string') return invalid(numberDisplay);
  const freezeHeader = checkBoolean(value.freezeHeader, 'freezeHeader');
  if (typeof freezeHeader === 'string') return invalid(freezeHeader);
  return {
    ok: true,
    settings: {
      fontSize,
      autosaveSeconds,
      numberDisplay: numberDisplay as NumberDisplay,
      freezeHeader,
    },
  };
}

function validateCanvas(value: Dict): EditorSettingsValidation {
  const unknown = unknownKey(value, ['autosaveSeconds', 'snapDefault']);
  if (unknown !== null) return invalid(unknown);
  const autosaveSeconds = checkWhole(
    value.autosaveSeconds,
    'autosaveSeconds',
    AUTOSAVE_MIN_SECONDS,
    AUTOSAVE_MAX_SECONDS,
  );
  if (typeof autosaveSeconds === 'string') return invalid(autosaveSeconds);
  const snapDefault = checkBoolean(value.snapDefault, 'snapDefault');
  if (typeof snapDefault === 'string') return invalid(snapDefault);
  return { ok: true, settings: { autosaveSeconds, snapDefault } };
}

/// Strict validation mirroring the Rust rules: unknown or missing fields,
/// wrong types, and out-of-range values are refused.
export function validateEditorSettings(
  kind: ContainerKind,
  value: unknown,
): EditorSettingsValidation {
  if (!isRecord(value)) return invalid('Settings must be a JSON object.');
  switch (kind) {
    case 'document':
      return validateDocument(value);
    case 'slides':
      return validateSlides(value);
    case 'spreadsheet':
      return validateSpreadsheet(value);
    case 'canvas':
      return validateCanvas(value);
    default:
      return invalid(`Unknown editor kind: ${String(kind)}.`);
  }
}

export interface ParsedEditorSettings<K extends ContainerKind = ContainerKind> {
  settings: EditorSettingsMap[K];
  invalidStored: boolean;
}

/// Parse stored settings (JSON text or an object). A missing value uses the
/// defaults with no notice; malformed, wrong-shaped, or out-of-range stored
/// JSON falls back to the defaults with `invalidStored = true`.
export function parseStoredEditorSettings<K extends ContainerKind>(
  kind: K,
  raw: unknown,
): ParsedEditorSettings<K> {
  const defaults = defaultEditorSettings(kind);
  if (raw === null || raw === undefined) {
    return { settings: defaults, invalidStored: false };
  }
  let value: unknown = raw;
  if (typeof raw === 'string') {
    try {
      value = JSON.parse(raw);
    } catch {
      return { settings: defaults, invalidStored: true };
    }
  }
  const result = validateEditorSettings(kind, value);
  if (!result.ok) return { settings: defaults, invalidStored: true };
  return { settings: result.settings as EditorSettingsMap[K], invalidStored: false };
}

/// Canonical JSON text for validated settings (key order follows the object
/// literal built by validation).
export function serializeEditorSettings(settings: EditorSettings): string {
  return JSON.stringify(settings);
}

export function numberDisplayLabel(mode: NumberDisplay): string {
  return NUMBER_DISPLAY_OPTIONS.find((option) => option.value === mode)?.label ?? 'General';
}

const NEGATIVE_ZERO_RE = /^-0(?:\.0+)?$/;

function cleanNegativeZero(text: string): string {
  return NEGATIVE_ZERO_RE.test(text) ? text.slice(1) : text;
}

function groupThousands(text: string): string {
  if (text.includes('e') || text.includes('E')) return text;
  const negative = text.startsWith('-');
  const body = negative ? text.slice(1) : text;
  const [integerPart, fractionPart] = body.split('.');
  const grouped = integerPart.replace(/\B(?=(\d{3})+(?!\d))/g, ',');
  const fraction = fractionPart !== undefined ? `.${fractionPart}` : '';
  return `${negative ? '-' : ''}${grouped}${fraction}`;
}

/// Format a finite number for the Spreadsheet grid and stats under the
/// view-only Number display setting. Raw cells, the formula bar, and the
/// saved CSV keep their text. Non-finite values show `#NUM!` like formulas.
export function formatDisplayNumber(value: number, mode: NumberDisplay): string {
  if (!Number.isFinite(value)) return '#NUM!';
  switch (mode) {
    case 'general':
      return formatFormulaNumber(value);
    case 'fixed0':
    case 'fixed1':
    case 'fixed2':
    case 'fixed3':
    case 'fixed4': {
      const digits = Number(mode.slice('fixed'.length));
      return cleanNegativeZero(value.toFixed(digits));
    }
    case 'thousands':
      return groupThousands(formatFormulaNumber(value));
    case 'percent': {
      const percent = value * 100;
      if (!Number.isFinite(percent)) return '#NUM!';
      return `${formatFormulaNumber(percent)}%`;
    }
  }
}

/// `12 / 40 words` for the selected slide and the Slides word limit.
export function formatSlideWordCount(count: number, limit: number): string {
  const safeCount = Number.isFinite(count) ? Math.max(0, Math.floor(count)) : 0;
  const safeLimit = Number.isFinite(limit) ? Math.max(0, Math.floor(limit)) : 0;
  return `${safeCount} / ${safeLimit} words`;
}

/// Non-blocking over-limit warning text, or null when within the limit.
export function slideWordLimitWarning(count: number, limit: number): string | null {
  const over = Math.floor(count) - Math.floor(limit);
  if (!Number.isFinite(over) || over <= 0) return null;
  return `Over limit by ${over} ${over === 1 ? 'word' : 'words'}`;
}

/// Remove spaces and tabs at the end of each line (Document trim-on-save).
export function trimTrailingLineSpaces(text: string): string {
  return text.replace(/[ \t]+(?=\r?\n|$)/g, '');
}

/// Text that Save writes for the current kind and settings. Only Document's
/// "Trim trailing spaces on save" option changes the text; every other kind
/// and setting saves the editor text unchanged.
export function effectiveSaveText(
  kind: ContainerKind,
  text: string,
  settings: EditorSettings,
): string {
  if (kind === 'document' && 'trimTrailingSpaces' in settings && settings.trimTrailingSpaces) {
    return trimTrailingLineSpaces(text);
  }
  return text;
}
