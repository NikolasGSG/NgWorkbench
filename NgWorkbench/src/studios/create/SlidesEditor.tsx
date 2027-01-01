import {
  useEffect,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
} from 'react';
import { EditorProblem } from './EditorProblem';
import { EmptyState } from './EmptyState';
import { formatSlideWordCount, slideWordLimitWarning } from './editor-settings';
import type { EditorStatus } from './editor-status';
import type { EditorJumpRequest } from './editor-search-location';
import {
  DEFAULT_SLIDE_THEME,
  SLIDE_THEMES,
  addBullet,
  addSlide,
  duplicateSlide,
  formatSlideTimer,
  moveBullet,
  moveSlide,
  parseSlides,
  removeBullet,
  removeSlide,
  resolveSlideLayout,
  serializeSlides,
  setBullet,
  setDeckTitle,
  setSlideTitle,
  slideTheme,
  slideWordCount,
  type Slide,
  type SlideDeck,
  type SlideLayout,
  type SlideLayoutChoice,
  type SlideThemeId,
} from './slides-model';

interface SlidesEditorProps {
  initialText: string;
  onChange: (text: string) => void;
  onStatusChange?: (status: EditorStatus) => void;
  /// One-shot search jump from Create search (E9).
  jumpRequest?: EditorJumpRequest | null;
  themeId?: SlideThemeId;
  wordLimit?: number;
  onThemeChange?: (theme: SlideThemeId) => void;
  readOnly?: boolean;
}

interface SlidesState {
  deck: SlideDeck | null;
  problem: string | null;
}

interface SlideCanvasProps {
  deck: SlideDeck;
  slide: Slide;
  index: number;
  layout: SlideLayout;
  theme: SlideThemeId;
  compact?: boolean;
}

const LAYOUT_OPTIONS: Array<{ value: SlideLayoutChoice; label: string }> = [
  { value: 'auto', label: 'Auto layout' },
  { value: 'title', label: 'Title slide' },
  { value: 'content', label: 'Title + bullets' },
  { value: 'section', label: 'Section divider' },
];

function readDeck(text: string): SlidesState {
  const parsed = parseSlides(text);
  if (!parsed.ok) {
    return { deck: null, problem: `line ${parsed.line} — ${parsed.error}` };
  }
  return { deck: parsed.deck, problem: null };
}

function visibleBullets(slide: Slide): string[] {
  return slide.bullets.map((b) => b.trim()).filter((b) => b !== '');
}

/// One rendered slide. The title/bullets come from the outline; the theme
/// and layout are view-only. Filmstrip thumbnails use the compact variant.
function SlideCanvas({ deck, slide, index, layout, theme, compact = false }: SlideCanvasProps) {
  const bullets = visibleBullets(slide);
  const density =
    bullets.length > 7
      ? ' slide-canvas--dense-lg'
      : bullets.length > 4
        ? ' slide-canvas--dense'
        : '';
  const classes = `${[
    'slide-canvas',
    `slide-canvas--${layout}`,
    `slides-theme--${theme}`,
    compact ? 'slide-canvas--compact' : 'slide-canvas--stage',
  ].join(' ')}${density}`;
  const deckTitle = deck.title.trim();
  const slideTitle = slide.title.trim();

  if (layout === 'title') {
    const headline = deckTitle !== '' ? deckTitle : slideTitle;
    const subtitle =
      deckTitle !== '' && slideTitle !== '' && slideTitle !== deckTitle ? slideTitle : '';
    return (
      <div className={classes} aria-label={`Slide ${index + 1} preview`}>
        <div className="slide-canvas__inner slide-canvas__inner--title">
          {deckTitle !== '' ? <div className="slide-canvas__eyebrow">Presentation</div> : null}
          <div className="slide-canvas__headline">
            {headline === '' ? <span className="slide-canvas__muted">Untitled deck</span> : headline}
          </div>
          {subtitle !== '' ? <div className="slide-canvas__subtitle">{subtitle}</div> : null}
          {bullets.length > 0 ? (
            <ul className="slide-canvas__bullets slide-canvas__bullets--tight">
              {bullets.map((bullet, i) => (
                <li key={i}>{bullet}</li>
              ))}
            </ul>
          ) : null}
        </div>
      </div>
    );
  }

  return (
    <div className={classes} aria-label={`Slide ${index + 1} preview`}>
      <div className="slide-canvas__inner">
        {deckTitle !== '' ? <div className="slide-canvas__eyebrow">{deckTitle}</div> : null}
        <div className="slide-canvas__title">
          {slideTitle === '' ? <span className="slide-canvas__muted">Untitled slide</span> : slideTitle}
        </div>
        {bullets.length > 0 ? (
          <ul className="slide-canvas__bullets">
            {bullets.map((bullet, i) => (
              <li key={i}>{bullet}</li>
            ))}
          </ul>
        ) : layout === 'content' && !compact ? (
          <p className="slide-canvas__empty">No bullets on this slide yet.</p>
        ) : null}
      </div>
      <div className="slide-canvas__number">{index + 1}</div>
    </div>
  );
}

/// Slides studio: visual stage, thumbnail filmstrip, view-only themes and
/// layouts, structured bullet editing, and a presenter overlay with timer,
/// progress, and next-slide preview. The saved file is still exactly the
/// documented Markdown outline: “# Deck”, “## Slide”, and “- bullet”.
export function SlidesEditor({
  initialText,
  onChange,
  onStatusChange,
  themeId = DEFAULT_SLIDE_THEME,
  wordLimit = 40,
  onThemeChange,
  readOnly = false,
  jumpRequest = null,
}: SlidesEditorProps) {
  const [state, setState] = useState<SlidesState>(() => readDeck(initialText));
  const [selectedRaw, setSelectedRaw] = useState(0);
  const [layoutChoice, setLayoutChoice] = useState<SlideLayoutChoice>('auto');
  const [presenting, setPresenting] = useState(false);
  const [presentIndex, setPresentIndex] = useState(0);
  const [timerSeconds, setTimerSeconds] = useState(0);
  const [timerRunning, setTimerRunning] = useState(true);
  const dialogRef = useRef<HTMLDivElement | null>(null);
  const lastJumpRef = useRef(0);
  const deck = state.deck;

  // Search jump (E9): select the slide that holds the match.
  useEffect(() => {
    if (jumpRequest === null || jumpRequest.location.kind !== 'slide') return;
    if (lastJumpRef.current === jumpRequest.seq) return;
    lastJumpRef.current = jumpRequest.seq;
    setPresenting(false);
    setSelectedRaw(jumpRequest.location.slide);
  }, [jumpRequest]);

  useEffect(() => {
    if (!presenting) return;
    dialogRef.current?.focus();
  }, [presenting]);

  useEffect(() => {
    if (!presenting || !timerRunning) return;
    const id = window.setInterval(() => setTimerSeconds((s) => s + 1), 1000);
    return () => window.clearInterval(id);
  }, [presenting, timerRunning]);

  useEffect(() => {
    if (!presenting || deck === null) return;
    const total = deck.slides.length;
    const handler = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        setPresenting(false);
        return;
      }
      if (event.key === 'ArrowRight' || event.key === ' ' || event.key === 'PageDown') {
        event.preventDefault();
        setPresentIndex((i) => Math.min(total - 1, i + 1));
      } else if (event.key === 'ArrowLeft' || event.key === 'PageUp') {
        event.preventDefault();
        setPresentIndex((i) => Math.max(0, i - 1));
      } else if (event.key === 'Home') {
        event.preventDefault();
        setPresentIndex(0);
      } else if (event.key === 'End') {
        event.preventDefault();
        setPresentIndex(total - 1);
      }
    };
    window.addEventListener('keydown', handler, true);
    return () => window.removeEventListener('keydown', handler, true);
  }, [presenting, deck]);

  useEffect(() => {
    if (onStatusChange === undefined) return;
    if (deck === null) {
      onStatusChange({ position: null, detail: null });
      return;
    }
    const count = deck.slides.length;
    const index = count === 0 ? 0 : Math.min(Math.max(0, selectedRaw), count - 1);
    const slide = count === 0 ? null : deck.slides[index];
    onStatusChange({
      position: { kind: 'slides', slideIndex: index, slideCount: count },
      detail: slide === null ? null : formatSlideWordCount(slideWordCount(slide), wordLimit),
    });
  }, [deck, selectedRaw, onStatusChange, wordLimit]);

  if (deck === null) {
    return (
      <EditorProblem
        problem={`This file is not a slide outline this editor can rewrite: ${state.problem ?? 'unknown problem'}`}
      >
        Editing is turned off so no content is lost. Open the file with the system default app
        (Containers tab → Open), fix it there, then use Reload from disk. The outline uses only
        “# Deck title”, “## Slide title”, and “- bullet” lines that start at the first column.
      </EditorProblem>
    );
  }

  const safeSelected =
    deck.slides.length === 0 ? 0 : Math.min(Math.max(0, selectedRaw), deck.slides.length - 1);
  const selectedSlide = deck.slides[safeSelected] ?? null;
  const selectedLayout = resolveSlideLayout(deck, safeSelected, layoutChoice);
  const theme = slideTheme(themeId);
  const selectedWordCount = selectedSlide === null ? 0 : slideWordCount(selectedSlide);
  const wordWarning = slideWordLimitWarning(selectedWordCount, wordLimit);

  const apply = (next: SlideDeck) => {
    if (readOnly) return;
    setState({ deck: next, problem: null });
    onChange(serializeSlides(next));
  };

  const selectSlide = (index: number) => {
    setSelectedRaw(index);
  };

  const addNewSlide = () => {
    const next = addSlide(deck);
    apply(next);
    setSelectedRaw(next.slides.length - 1);
  };

  const duplicateSelected = () => {
    if (selectedSlide === null) return;
    const next = duplicateSlide(deck, safeSelected);
    apply(next);
    setSelectedRaw(safeSelected + 1);
  };

  const moveSelected = (delta: -1 | 1) => {
    if (selectedSlide === null) return;
    const next = moveSlide(deck, safeSelected, delta);
    if (next === deck) return;
    apply(next);
    setSelectedRaw(safeSelected + delta);
  };

  const removeSelected = () => {
    if (selectedSlide === null) return;
    const next = removeSlide(deck, safeSelected);
    apply(next);
    setSelectedRaw(Math.min(safeSelected, Math.max(0, next.slides.length - 1)));
  };

  const startPresenting = () => {
    if (deck.slides.length === 0) return;
    setPresentIndex(safeSelected);
    setTimerSeconds(0);
    setTimerRunning(true);
    setPresenting(true);
  };

  // Keep Tab focus inside the modal presenter overlay.
  const onDialogKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    if (event.key !== 'Tab') return;
    const root = dialogRef.current;
    if (root === null) return;
    const focusables = Array.from(
      root.querySelectorAll<HTMLElement>('button:not(:disabled), [tabindex]:not([tabindex="-1"])'),
    );
    if (focusables.length === 0) return;
    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    const active = document.activeElement;
    if (event.shiftKey && (active === first || active === root)) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && (active === last || active === root)) {
      event.preventDefault();
      first.focus();
    }
  };

  const presentSlide = deck.slides[presentIndex] ?? null;
  const nextPresentSlide = deck.slides[presentIndex + 1] ?? null;
  const deckTitle = deck.title.trim();

  return (
    <div className="slides-editor">
      <div className="slides-editor__topbar">
        <label className="create-studio__field slides-editor__deck-title">
          Deck title
          <input
            className="create-studio__input"
            value={deck.title}
            readOnly={readOnly}
            placeholder="Deck title (optional)"
            onChange={(e) => apply(setDeckTitle(deck, e.target.value))}
          />
        </label>
        <label className="create-studio__field">
          Theme (view only)
          <select
            className="create-studio__select"
            value={themeId}
            onChange={(e) => {
              if (onThemeChange !== undefined) onThemeChange(e.target.value as SlideThemeId);
            }}
            title={theme.description}
          >
            {SLIDE_THEMES.map((t) => (
              <option key={t.id} value={t.id}>
                {t.name}
              </option>
            ))}
          </select>
        </label>
        <button
          type="button"
          className="create-studio__btn slides-editor__present-btn"
          onClick={startPresenting}
          disabled={deck.slides.length === 0}
          title="Open the presenter view from the selected slide"
        >
          Present
        </button>
      </div>

      <div className="slides-editor__workspace">
        <aside className="slides-editor__filmstrip" aria-label="Slides">
          <div className="slides-editor__bar-head">
            <span>Slides</span>
            <span className="slides-editor__count">{deck.slides.length}</span>
          </div>
          {deck.slides.length === 0 ? (
            <p className="create-studio__hint">No slides yet.</p>
          ) : (
            <ol className="slides-editor__thumbs">
              {deck.slides.map((slide, index) => {
                const layout = resolveSlideLayout(deck, index, layoutChoice);
                return (
                  <li key={index}>
                    <button
                      type="button"
                      className={
                        index === safeSelected
                          ? 'slides-editor__thumb slides-editor__thumb--active'
                          : 'slides-editor__thumb'
                      }
                      aria-label={`Select slide ${index + 1}${slide.title.trim() ? `: ${slide.title.trim()}` : ''}`}
                      aria-current={index === safeSelected ? 'true' : undefined}
                      onClick={() => selectSlide(index)}
                    >
                      <span className="slides-editor__thumb-number">{index + 1}</span>
                      <span className="slides-editor__thumb-canvas">
                        <SlideCanvas
                          deck={deck}
                          slide={slide}
                          index={index}
                          layout={layout}
                          theme={themeId}
                          compact
                        />
                      </span>
                    </button>
                  </li>
                );
              })}
            </ol>
          )}
          {!readOnly ? (
            <button
              type="button"
              className="create-studio__btn create-studio__btn--small slides-editor__add-slide"
              onClick={addNewSlide}
            >
              + Add slide
            </button>
          ) : null}
        </aside>

        <section className="slides-editor__center" aria-label="Selected slide">
          {selectedSlide === null ? (
            <div className="slides-editor__empty">
              <EmptyState
                title="No slides yet"
                action={
                  readOnly ? undefined : (
                    <button type="button" className="create-studio__btn" onClick={addNewSlide}>
                      Add first slide
                    </button>
                  )
                }
              >
                This deck has no slides yet. Add the first slide to start building the deck.
              </EmptyState>
            </div>
          ) : (
            <>
              <div className="slides-editor__stage">
                <SlideCanvas
                  deck={deck}
                  slide={selectedSlide}
                  index={safeSelected}
                  layout={selectedLayout}
                  theme={themeId}
                />
              </div>
              <div className="slides-editor__stagebar">
                <div className="editor-frame__actions">
                  <button
                    type="button"
                    className="create-studio__btn create-studio__btn--small"
                    onClick={() => selectSlide(safeSelected - 1)}
                    disabled={safeSelected === 0}
                    title="Previous slide"
                  >
                    ← Previous
                  </button>
                  <span className="slides-editor__position">
                    Slide {safeSelected + 1} of {deck.slides.length}
                  </span>
                  <button
                    type="button"
                    className="create-studio__btn create-studio__btn--small"
                    onClick={() => selectSlide(safeSelected + 1)}
                    disabled={safeSelected === deck.slides.length - 1}
                    title="Next slide"
                  >
                    Next →
                  </button>
                </div>
                <label className="create-studio__field slides-editor__layout-field">
                  Stage layout (view only)
                  <select
                    className="create-studio__select"
                    value={layoutChoice}
                    onChange={(e) => setLayoutChoice(e.target.value as SlideLayoutChoice)}
                  >
                    {LAYOUT_OPTIONS.map((option) => (
                      <option key={option.value} value={option.value}>
                        {option.label}
                      </option>
                    ))}
                  </select>
                </label>
              </div>
            </>
          )}
        </section>

        <aside className="slides-editor__inspector" aria-label="Slide editor">
          {selectedSlide === null ? (
            <p className="create-studio__hint">Select or add a slide to edit it.</p>
          ) : (
            <>
              <div className="slides-editor__bar-head">
                <span>
                  {readOnly ? 'Slide' : 'Edit slide'} {safeSelected + 1}
                </span>
                <span className="slides-editor__theme-name">{theme.name}</span>
              </div>
              <p
                className={
                  wordWarning !== null
                    ? 'slides-editor__wordcount slides-editor__wordcount--over'
                    : 'slides-editor__wordcount'
                }
              >
                {formatSlideWordCount(selectedWordCount, wordLimit)}
                {wordWarning !== null ? ` · ${wordWarning}` : ''}
              </p>
              <label className="create-studio__field">
                Slide title
                <input
                  className="create-studio__input"
                  value={selectedSlide.title}
                  readOnly={readOnly}
                  placeholder="Slide title"
                  onChange={(e) => apply(setSlideTitle(deck, safeSelected, e.target.value))}
                />
              </label>
              <div className="slides-editor__bullets-head">
                <span className="create-studio__field">Bullets</span>
                {!readOnly ? (
                  <button
                    type="button"
                    className="create-studio__btn create-studio__btn--small"
                    onClick={() => apply(addBullet(deck, safeSelected))}
                  >
                    + Add bullet
                  </button>
                ) : null}
              </div>
              {selectedSlide.bullets.length === 0 ? (
                <p className="create-studio__hint">
                  No bullets yet. A slide with no bullets previews as a title or section slide.
                </p>
              ) : (
                <ol className="slides-editor__bullets">
                  {selectedSlide.bullets.map((bullet, index) => (
                    <li key={index} className="slides-editor__bullet">
                      <input
                        className="create-studio__input slides-editor__bullet-input"
                        aria-label={`Bullet ${index + 1}`}
                        value={bullet}
                        readOnly={readOnly}
                        placeholder="Bullet text"
                        onChange={(e) => apply(setBullet(deck, safeSelected, index, e.target.value))}
                      />
                      {!readOnly ? (
                        <div className="slides-editor__bullet-actions">
                        <button
                          type="button"
                          className="slides-editor__icon-btn"
                          aria-label={`Move bullet ${index + 1} up`}
                          title="Move bullet up"
                          disabled={index === 0}
                          onClick={() => apply(moveBullet(deck, safeSelected, index, -1))}
                        >
                          ↑
                        </button>
                        <button
                          type="button"
                          className="slides-editor__icon-btn"
                          aria-label={`Move bullet ${index + 1} down`}
                          title="Move bullet down"
                          disabled={index === selectedSlide.bullets.length - 1}
                          onClick={() => apply(moveBullet(deck, safeSelected, index, 1))}
                        >
                          ↓
                        </button>
                        <button
                          type="button"
                          className="slides-editor__icon-btn slides-editor__icon-btn--danger"
                          aria-label={`Remove bullet ${index + 1}`}
                          title="Remove bullet"
                          onClick={() => apply(removeBullet(deck, safeSelected, index))}
                        >
                          ×
                        </button>
                        </div>
                      ) : null}
                    </li>
                  ))}
                </ol>
              )}
              {!readOnly ? (
              <div className="slides-editor__slide-actions">
                <button
                  type="button"
                  className="create-studio__btn create-studio__btn--small"
                  onClick={() => moveSelected(-1)}
                  disabled={safeSelected === 0}
                  title="Move this slide earlier"
                >
                  ↑ Move slide up
                </button>
                <button
                  type="button"
                  className="create-studio__btn create-studio__btn--small"
                  onClick={() => moveSelected(1)}
                  disabled={safeSelected === deck.slides.length - 1}
                  title="Move this slide later"
                >
                  ↓ Move slide down
                </button>
                <button
                  type="button"
                  className="create-studio__btn create-studio__btn--small"
                  onClick={duplicateSelected}
                  title="Insert a copy after this slide"
                >
                  Duplicate
                </button>
                <button
                  type="button"
                  className="create-studio__btn create-studio__btn--small create-studio__btn--danger"
                  onClick={removeSelected}
                  title="Remove this slide"
                >
                  Remove slide
                </button>
              </div>
              ) : null}
              <p className="create-studio__hint">
                Empty bullets are dropped when saving. Theme and stage layout are preview settings
                only — the saved file stays the plain outline.
              </p>
            </>
          )}
        </aside>
      </div>

      <p className="create-studio__hint">
        Saved as the plain Markdown outline in the file: “# Deck title”, “## Slide title”, and one
        “- bullet” line per point. Presenter view has no speaker notes because the outline format
        has no notes field.
      </p>

      {presenting && presentSlide !== null ? (
        <div
          ref={dialogRef}
          className="slideshow"
          role="dialog"
          aria-modal="true"
          aria-label={`Presenter view: ${deckTitle || 'Untitled deck'}`}
          data-slideshow-open="true"
          tabIndex={-1}
          onKeyDown={onDialogKeyDown}
        >
          <header className="slideshow__bar">
            <div className="slideshow__deck">
              <span className="slideshow__eyebrow">Presenter view</span>
              <strong>{deckTitle || 'Untitled deck'}</strong>
            </div>
            <div className="slideshow__controls">
              <span className="slideshow__counter" aria-live="polite">
                {presentIndex + 1} / {deck.slides.length}
              </span>
              <span className="slideshow__timer" role="timer" aria-label="Elapsed time">
                {formatSlideTimer(timerSeconds)}
              </span>
              <button
                type="button"
                className="slideshow__btn"
                onClick={() => setTimerRunning((v) => !v)}
              >
                {timerRunning ? 'Pause timer' : 'Resume timer'}
              </button>
              <button
                type="button"
                className="slideshow__btn"
                onClick={() => {
                  setTimerSeconds(0);
                  setTimerRunning(true);
                }}
              >
                Reset timer
              </button>
              <button
                type="button"
                className="slideshow__btn slideshow__btn--exit"
                onClick={() => setPresenting(false)}
              >
                Exit (Esc)
              </button>
            </div>
          </header>
          <div className="slideshow__progress" aria-hidden="true">
            <span
              className="slideshow__progress-fill"
              style={{ width: `${((presentIndex + 1) / deck.slides.length) * 100}%` }}
            />
          </div>
          <main className="slideshow__stage">
            <SlideCanvas
              deck={deck}
              slide={presentSlide}
              index={presentIndex}
              layout={resolveSlideLayout(deck, presentIndex, layoutChoice)}
              theme={themeId}
            />
          </main>
          <footer className="slideshow__footer">
            <button
              type="button"
              className="slideshow__btn"
              onClick={() => setPresentIndex((i) => Math.max(0, i - 1))}
              disabled={presentIndex === 0}
            >
              ← Previous
            </button>
            <div className="slideshow__next" aria-label="Next slide preview">
              <span className="slideshow__next-label">
                {nextPresentSlide !== null ? 'Next up' : 'End of deck'}
              </span>
              {nextPresentSlide !== null ? (
                <div className="slideshow__next-card">
                  <SlideCanvas
                    deck={deck}
                    slide={nextPresentSlide}
                    index={presentIndex + 1}
                    layout={resolveSlideLayout(deck, presentIndex + 1, layoutChoice)}
                    theme={themeId}
                    compact
                  />
                </div>
              ) : null}
            </div>
            <button
              type="button"
              className="slideshow__btn"
              onClick={() => setPresentIndex((i) => Math.min(deck.slides.length - 1, i + 1))}
              disabled={presentIndex === deck.slides.length - 1}
            >
              Next →
            </button>
          </footer>
        </div>
      ) : null}
    </div>
  );
}
