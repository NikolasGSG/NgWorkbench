import { useEffect, useState, type ReactNode } from 'react';
import type { ContainerKind } from '../../core-api/types';
import { kindLabel } from './container-format';
import {
  AUTOSAVE_MAX_SECONDS,
  AUTOSAVE_MIN_SECONDS,
  DOCUMENT_FONT_SIZES,
  NUMBER_DISPLAY_OPTIONS,
  SLIDE_WORD_LIMIT_MAX,
  SLIDE_WORD_LIMIT_MIN,
  SPREADSHEET_FONT_SIZES,
  TAB_SIZES,
  type CanvasSettings,
  type DocumentSettings,
  type EditorSettings,
  type NumberDisplay,
  type SlidesSettings,
  type SpreadsheetSettings,
} from './editor-settings';
import { EditorDialog } from './EditorDialog';
import { SLIDE_THEMES, type SlideThemeId } from './slides-model';

interface EditorSettingsPanelProps {
  kind: ContainerKind;
  settings: EditorSettings;
  invalidStored: boolean;
  busy: boolean;
  error: string | null;
  onChange: (next: EditorSettings) => void;
  onReset: () => void;
  onClose: () => void;
}

interface CheckFieldProps {
  label: string;
  checked: boolean;
  hint?: string;
  disabled: boolean;
  onChange: (checked: boolean) => void;
}

function CheckField({ label, checked, hint, disabled, onChange }: CheckFieldProps) {
  return (
    <label className="editor-settings__check">
      <input
        type="checkbox"
        checked={checked}
        disabled={disabled}
        onChange={(event) => onChange(event.target.checked)}
      />
      <span className="editor-settings__check-text">
        <span className="editor-settings__check-label">{label}</span>
        {hint !== undefined ? <span className="create-studio__hint">{hint}</span> : null}
      </span>
    </label>
  );
}

interface NumberFieldProps {
  label: string;
  value: number;
  min: number;
  max: number;
  suffix?: string;
  hint?: string;
  disabled: boolean;
  onCommit: (value: number) => void;
}

/// Whole-number field that keeps a local draft so the input can be cleared
/// while typing; only an in-range whole number is committed. On blur an
/// invalid draft snaps back to the last committed value.
function NumberField({
  label,
  value,
  min,
  max,
  suffix = '',
  hint,
  disabled,
  onCommit,
}: NumberFieldProps) {
  const [draft, setDraft] = useState(String(value));
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setDraft(String(value));
    setError(null);
  }, [value]);

  const handleChange = (raw: string) => {
    setDraft(raw);
    const trimmed = raw.trim();
    const parsed = Number(trimmed);
    if (
      trimmed === '' ||
      !/^\d+$/.test(trimmed) ||
      !Number.isInteger(parsed) ||
      parsed < min ||
      parsed > max
    ) {
      setError(`Enter a whole number from ${min} to ${max}.`);
      return;
    }
    setError(null);
    if (parsed !== value) onCommit(parsed);
  };

  return (
    <label className="create-studio__field editor-settings__field">
      {label}
      <span className="editor-settings__number">
        <input
          className="create-studio__input"
          type="number"
          inputMode="numeric"
          min={min}
          max={max}
          step={1}
          value={draft}
          disabled={disabled}
          aria-invalid={error !== null}
          onChange={(event) => handleChange(event.target.value)}
          onBlur={() => {
            if (error !== null) {
              setDraft(String(value));
              setError(null);
            }
          }}
        />
        {suffix !== '' ? <span className="editor-settings__suffix">{suffix}</span> : null}
      </span>
      {error !== null ? (
        <span className="editor-settings__error" role="alert">
          {error}
        </span>
      ) : hint !== undefined ? (
        <span className="create-studio__hint">{hint}</span>
      ) : null}
    </label>
  );
}

interface SelectFieldProps {
  label: string;
  value: string | number;
  disabled: boolean;
  title?: string;
  onChange: (value: string) => void;
  children: ReactNode;
}

function SelectField({ label, value, disabled, title, onChange, children }: SelectFieldProps) {
  return (
    <label className="create-studio__field editor-settings__field" title={title}>
      {label}
      <select
        className="create-studio__select"
        value={value}
        disabled={disabled}
        onChange={(event) => onChange(event.target.value)}
      >
        {children}
      </select>
    </label>
  );
}

/// Shared per-editor Settings panel (E2, C5). Every change applies at once
/// and is saved to the existing settings table; Reset to defaults writes the
/// documented defaults for the kind. Project files are never touched.
export function EditorSettingsPanel({
  kind,
  settings,
  invalidStored,
  busy,
  error,
  onChange,
  onReset,
  onClose,
}: EditorSettingsPanelProps) {
  const autosaveHint =
    'Autosave interval for drafts in seconds. Drafts save after 1.5 s idle and at least this often while you type; they never change the project file.';
  let fields: ReactNode;
  switch (kind) {
    case 'document': {
      const s = settings as DocumentSettings;
      fields = (
        <>
          <CheckField
            label="Word wrap"
            checked={s.wordWrap}
            disabled={busy}
            hint="Wrap long lines in the Markdown source. Preview always wraps."
            onChange={(wordWrap) => onChange({ ...s, wordWrap })}
          />
          <SelectField
            label="Font size"
            value={s.fontSize}
            disabled={busy}
            onChange={(value) => onChange({ ...s, fontSize: Number(value) })}
          >
            {DOCUMENT_FONT_SIZES.map((size) => (
              <option key={size} value={size}>
                {size} px
              </option>
            ))}
          </SelectField>
          <SelectField
            label="Tab size"
            value={s.tabSize}
            disabled={busy}
            onChange={(value) => onChange({ ...s, tabSize: Number(value) })}
          >
            {TAB_SIZES.map((size) => (
              <option key={size} value={size}>
                {size} spaces
              </option>
            ))}
          </SelectField>
          <NumberField
            label="Autosave interval"
            value={s.autosaveSeconds}
            min={AUTOSAVE_MIN_SECONDS}
            max={AUTOSAVE_MAX_SECONDS}
            suffix="seconds"
            hint={autosaveHint}
            disabled={busy}
            onCommit={(autosaveSeconds) => onChange({ ...s, autosaveSeconds })}
          />
          <CheckField
            label="Trim trailing spaces on save"
            checked={s.trimTrailingSpaces}
            disabled={busy}
            hint="Removes spaces and tabs at the end of each line when this document is saved."
            onChange={(trimTrailingSpaces) => onChange({ ...s, trimTrailingSpaces })}
          />
        </>
      );
      break;
    }
    case 'slides': {
      const s = settings as SlidesSettings;
      fields = (
        <>
          <SelectField
            label="Theme (view only)"
            value={s.theme}
            disabled={busy}
            title={SLIDE_THEMES.find((theme) => theme.id === s.theme)?.description}
            onChange={(value) => onChange({ ...s, theme: value as SlideThemeId })}
          >
            {SLIDE_THEMES.map((theme) => (
              <option key={theme.id} value={theme.id}>
                {theme.name}
              </option>
            ))}
          </SelectField>
          <NumberField
            label="Word limit per slide"
            value={s.wordLimit}
            min={SLIDE_WORD_LIMIT_MIN}
            max={SLIDE_WORD_LIMIT_MAX}
            suffix="words"
            hint="Counts the slide title and its bullets. A slide over the limit shows a non-blocking warning."
            disabled={busy}
            onCommit={(wordLimit) => onChange({ ...s, wordLimit })}
          />
          <NumberField
            label="Autosave interval"
            value={s.autosaveSeconds}
            min={AUTOSAVE_MIN_SECONDS}
            max={AUTOSAVE_MAX_SECONDS}
            suffix="seconds"
            hint={autosaveHint}
            disabled={busy}
            onCommit={(autosaveSeconds) => onChange({ ...s, autosaveSeconds })}
          />
        </>
      );
      break;
    }
    case 'spreadsheet': {
      const s = settings as SpreadsheetSettings;
      fields = (
        <>
          <SelectField
            label="Font size"
            value={s.fontSize}
            disabled={busy}
            onChange={(value) => onChange({ ...s, fontSize: Number(value) })}
          >
            {SPREADSHEET_FONT_SIZES.map((size) => (
              <option key={size} value={size}>
                {size} px
              </option>
            ))}
          </SelectField>
          <SelectField
            label="Number display (view only)"
            value={s.numberDisplay}
            disabled={busy}
            onChange={(value) => onChange({ ...s, numberDisplay: value as NumberDisplay })}
          >
            {NUMBER_DISPLAY_OPTIONS.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </SelectField>
          <CheckField
            label="Freeze header row"
            checked={s.freezeHeader}
            disabled={busy}
            hint="Keeps the first row visible while the grid scrolls. View only; the CSV is unchanged."
            onChange={(freezeHeader) => onChange({ ...s, freezeHeader })}
          />
          <NumberField
            label="Autosave interval"
            value={s.autosaveSeconds}
            min={AUTOSAVE_MIN_SECONDS}
            max={AUTOSAVE_MAX_SECONDS}
            suffix="seconds"
            hint={autosaveHint}
            disabled={busy}
            onCommit={(autosaveSeconds) => onChange({ ...s, autosaveSeconds })}
          />
        </>
      );
      break;
    }
    case 'canvas': {
      const s = settings as CanvasSettings;
      fields = (
        <>
          <CheckField
            label="Snap to grid by default"
            checked={s.snapDefault}
            disabled={busy}
            hint="New canvas sessions start with 16 px snap on. The Snap toggle in the canvas toolbar still changes the current session."
            onChange={(snapDefault) => onChange({ ...s, snapDefault })}
          />
          <NumberField
            label="Autosave interval"
            value={s.autosaveSeconds}
            min={AUTOSAVE_MIN_SECONDS}
            max={AUTOSAVE_MAX_SECONDS}
            suffix="seconds"
            hint={autosaveHint}
            disabled={busy}
            onCommit={(autosaveSeconds) => onChange({ ...s, autosaveSeconds })}
          />
        </>
      );
      break;
    }
  }

  return (
    <EditorDialog title={`Settings — ${kindLabel(kind)}`} busy={busy} onClose={onClose}>
      <p className="create-studio__hint editor-settings__intro">
        Settings apply immediately and are stored in the app database. They never change project
        files.
      </p>
      {invalidStored ? (
        <p className="editor-frame__notice" role="status">
          Saved settings for this editor were invalid. Default settings are in use. Choose Reset
          to defaults to replace them.
        </p>
      ) : null}
      {error !== null ? (
        <p className="error-text" role="alert">
          {error}
        </p>
      ) : null}
      <div className="editor-settings__grid">{fields}</div>
      <div className="editor-dialog__actions editor-settings__actions">
        <button type="button" className="create-studio__btn" onClick={onReset} disabled={busy}>
          Reset to defaults
        </button>
        <button type="button" className="create-studio__btn" onClick={onClose} disabled={busy}>
          Done
        </button>
      </div>
    </EditorDialog>
  );
}
