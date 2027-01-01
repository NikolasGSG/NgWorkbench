/// Pure slide-outline model for the Create studio slides editor (Stage B).
/// The file format is the documented plain-text outline:
///   # Deck title        (optional, once, before the first slide)
///   ## Slide title
///   - bullet
/// Blank lines are ignored. Lines must start at the first column (indented
/// lines are refused, not flattened). Any other non-empty line makes the file
/// unreadable by this editor: the editor refuses such files instead of
/// rewriting them and losing content. No React, no IPC.

export interface Slide {
  title: string;
  bullets: string[];
}

export interface SlideDeck {
  title: string;
  slides: Slide[];
}

export type SlidesParseResult =
  | { ok: true; deck: SlideDeck }
  | { ok: false; error: string; line: number };

export function parseSlides(text: string): SlidesParseResult {
  const lines = text.split(/\r?\n/);
  let title = '';
  let sawDeckTitle = false;
  const slides: Slide[] = [];
  for (let i = 0; i < lines.length; i++) {
    const raw = lines[i];
    if (raw.trim() === '') continue;
    if (/^\s/.test(raw)) {
      return {
        ok: false,
        error: 'Indented lines are not supported; keep outline lines flush left.',
        line: i + 1,
      };
    }
    const line = raw.trimEnd();
    if (line.startsWith('## ')) {
      slides.push({ title: line.slice(3).trim(), bullets: [] });
      continue;
    }
    if (line === '##') {
      slides.push({ title: '', bullets: [] });
      continue;
    }
    if (line.startsWith('# ')) {
      if (sawDeckTitle || slides.length > 0) {
        return {
          ok: false,
          error: 'Only one deck title (# ...) is allowed, and only before the first slide.',
          line: i + 1,
        };
      }
      title = line.slice(2).trim();
      sawDeckTitle = true;
      continue;
    }
    if (line.startsWith('- ')) {
      if (slides.length === 0) {
        return {
          ok: false,
          error: 'Bullet lines must come after a slide header (## ...).',
          line: i + 1,
        };
      }
      slides[slides.length - 1].bullets.push(line.slice(2).trim());
      continue;
    }
    return {
      ok: false,
      error: `Unsupported line: “${line.slice(0, 40)}”.`,
      line: i + 1,
    };
  }
  return { ok: true, deck: { title, slides } };
}

/// Serialize a deck back to the outline text. Empty bullet lines are dropped
/// and surrounding spaces are trimmed; the result parses back to the same
/// deck (with those normalizations applied).
export function serializeSlides(deck: SlideDeck): string {
  const blocks: string[] = [];
  const title = deck.title.trim();
  if (title !== '') blocks.push(`# ${title}`);
  for (const slide of deck.slides) {
    const header = `## ${slide.title.trim()}`.trimEnd();
    const parts = [header];
    const bullets = slide.bullets.map((b) => b.trim()).filter((b) => b !== '');
    if (bullets.length > 0) {
      parts.push(bullets.map((b) => `- ${b}`).join('\n'));
    }
    blocks.push(parts.join('\n\n'));
  }
  if (blocks.length === 0) return '';
  return `${blocks.join('\n\n')}\n`;
}

export function setDeckTitle(deck: SlideDeck, title: string): SlideDeck {
  return { ...deck, title };
}

/// Append a new slide named "Slide N" where N is the next slide number.
export function addSlide(deck: SlideDeck): SlideDeck {
  return {
    ...deck,
    slides: [...deck.slides, { title: `Slide ${deck.slides.length + 1}`, bullets: [] }],
  };
}

export function removeSlide(deck: SlideDeck, index: number): SlideDeck {
  return { ...deck, slides: deck.slides.filter((_, i) => i !== index) };
}

/// Move a slide one position up (delta -1) or down (delta 1); out-of-range
/// moves leave the deck unchanged.
export function moveSlide(deck: SlideDeck, index: number, delta: -1 | 1): SlideDeck {
  const target = index + delta;
  if (index < 0 || index >= deck.slides.length || target < 0 || target >= deck.slides.length) {
    return deck;
  }
  const slides = [...deck.slides];
  [slides[index], slides[target]] = [slides[target], slides[index]];
  return { ...deck, slides };
}

export function setSlideTitle(deck: SlideDeck, index: number, title: string): SlideDeck {
  return {
    ...deck,
    slides: deck.slides.map((slide, i) => (i === index ? { ...slide, title } : slide)),
  };
}

export function setSlideBullets(deck: SlideDeck, index: number, bullets: string[]): SlideDeck {
  return {
    ...deck,
    slides: deck.slides.map((slide, i) => (i === index ? { ...slide, bullets } : slide)),
  };
}

/// Insert a copy of a slide directly after it. An empty title stays empty;
/// other titles get a " copy" suffix so the filmstrip stays readable.
export function duplicateSlide(deck: SlideDeck, index: number): SlideDeck {
  const source = deck.slides[index];
  if (!source) return deck;
  const copy: Slide = {
    title: source.title.trim() === '' ? '' : `${source.title} copy`,
    bullets: [...source.bullets],
  };
  const slides = [...deck.slides];
  slides.splice(index + 1, 0, copy);
  return { ...deck, slides };
}

/// Append an empty bullet to a slide. The bullet is a draft until text is
/// typed; the serializer drops empty bullet lines when saving.
export function addBullet(deck: SlideDeck, slideIndex: number): SlideDeck {
  return {
    ...deck,
    slides: deck.slides.map((slide, i) =>
      i === slideIndex ? { ...slide, bullets: [...slide.bullets, ''] } : slide,
    ),
  };
}

export function setBullet(
  deck: SlideDeck,
  slideIndex: number,
  bulletIndex: number,
  text: string,
): SlideDeck {
  return {
    ...deck,
    slides: deck.slides.map((slide, i) =>
      i === slideIndex
        ? { ...slide, bullets: slide.bullets.map((b, j) => (j === bulletIndex ? text : b)) }
        : slide,
    ),
  };
}

export function removeBullet(
  deck: SlideDeck,
  slideIndex: number,
  bulletIndex: number,
): SlideDeck {
  return {
    ...deck,
    slides: deck.slides.map((slide, i) =>
      i === slideIndex
        ? { ...slide, bullets: slide.bullets.filter((_, j) => j !== bulletIndex) }
        : slide,
    ),
  };
}

/// Move a bullet one position up or down; out-of-range moves leave the deck
/// unchanged.
export function moveBullet(
  deck: SlideDeck,
  slideIndex: number,
  bulletIndex: number,
  delta: -1 | 1,
): SlideDeck {
  const slide = deck.slides[slideIndex];
  if (!slide) return deck;
  const target = bulletIndex + delta;
  if (bulletIndex < 0 || bulletIndex >= slide.bullets.length || target < 0 || target >= slide.bullets.length) {
    return deck;
  }
  const bullets = [...slide.bullets];
  [bullets[bulletIndex], bullets[target]] = [bullets[target], bullets[bulletIndex]];
  return {
    ...deck,
    slides: deck.slides.map((s, i) => (i === slideIndex ? { ...s, bullets } : s)),
  };
}

/// Stage layout choice. It is view-only: the file stores only the outline.
export type SlideLayoutChoice = 'auto' | 'title' | 'content' | 'section';
export type SlideLayout = 'title' | 'content' | 'section';

/// Resolve the stage layout for a slide. Auto gives slide 1 a title layout
/// when it has no bullets, other bullet-free slides a section layout, and
/// every slide with bullets a content layout.
export function resolveSlideLayout(
  deck: SlideDeck,
  index: number,
  choice: SlideLayoutChoice = 'auto',
): SlideLayout {
  if (choice !== 'auto') return choice;
  const slide = deck.slides[index];
  if (!slide) return 'section';
  if (slide.bullets.filter((b) => b.trim() !== '').length > 0) return 'content';
  return index === 0 ? 'title' : 'section';
}

export interface SlideTheme {
  id: SlideThemeId;
  name: string;
  description: string;
}

export type SlideThemeId = 'paper' | 'forest' | 'ink' | 'sunset';

/// View-only presentation themes. They style the stage, filmstrip, and
/// presenter view; nothing about a theme is written to the outline file.
export const SLIDE_THEMES: SlideTheme[] = [
  { id: 'paper', name: 'Paper', description: 'Warm paper with forest accents' },
  { id: 'forest', name: 'Forest', description: 'Deep green with cream text' },
  { id: 'ink', name: 'Ink', description: 'Dark slate with light text and a green accent' },
  { id: 'sunset', name: 'Sunset', description: 'Cream with terracotta accents' },
];

export const DEFAULT_SLIDE_THEME: SlideThemeId = 'paper';

export function slideTheme(id: string): SlideTheme {
  return SLIDE_THEMES.find((theme) => theme.id === id) ?? SLIDE_THEMES[0];
}

/// Whitespace-separated word count for one slide: non-empty title and
/// bullets. Empty bullets count as zero words.
export function slideWordCount(slide: Slide): number {
  let words = 0;
  for (const part of [slide.title, ...slide.bullets]) {
    const trimmed = part.trim();
    if (trimmed !== '') words += trimmed.split(/\s+/).length;
  }
  return words;
}

/// Presenter timer text: 0 → "00:00", 65 → "01:05", 3600 → "1:00:00".
export function formatSlideTimer(totalSeconds: number): string {
  const safe = Number.isFinite(totalSeconds) ? Math.max(0, Math.floor(totalSeconds)) : 0;
  const hours = Math.floor(safe / 3600);
  const minutes = Math.floor((safe % 3600) / 60);
  const seconds = safe % 60;
  const pad = (n: number) => String(n).padStart(2, '0');
  if (hours > 0) return `${hours}:${pad(minutes)}:${pad(seconds)}`;
  return `${pad(minutes)}:${pad(seconds)}`;
}
