import { describe, it, expect } from 'vitest';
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
  setSlideBullets,
  setSlideTitle,
  slideTheme,
  type SlideDeck,
} from './slides-model';

const STARTER = '# Deck\n\n## Slide 1\n\n- Point one\n';

function expectOk(text: string): SlideDeck {
  const result = parseSlides(text);
  if (!result.ok) throw new Error(`expected ok, got line ${result.line}: ${result.error}`);
  return result.deck;
}

describe('parseSlides', () => {
  it('parses the starter outline', () => {
    expect(expectOk(STARTER)).toEqual({
      title: 'Deck',
      slides: [{ title: 'Slide 1', bullets: ['Point one'] }],
    });
  });

  it('accepts an empty file and blank lines', () => {
    expect(expectOk('')).toEqual({ title: '', slides: [] });
    expect(expectOk('\n\n  \n')).toEqual({ title: '', slides: [] });
  });

  it('accepts CRLF, trailing spaces, and slides before any deck title', () => {
    expect(expectOk('# Deck  \r\n## A \r\n- one\r\n- two\r\n')).toEqual({
      title: 'Deck',
      slides: [{ title: 'A', bullets: ['one', 'two'] }],
    });
    expect(expectOk('## Only slide\n\n- x\n- y')).toEqual({
      title: '',
      slides: [{ title: 'Only slide', bullets: ['x', 'y'] }],
    });
  });

  it('accepts an empty slide title and a slide without bullets', () => {
    expect(expectOk('##\n- b')).toEqual({ title: '', slides: [{ title: '', bullets: ['b'] }] });
    expect(expectOk('## Quiet\n').slides[0]).toEqual({ title: 'Quiet', bullets: [] });
  });

  it('rejects lines outside the outline grammar with their line number', () => {
    const cases: Array<[string, number]> = [
      ['- orphan bullet', 1],
      ['# Deck\n\nPlain paragraph', 3],
      ['#Deck', 1],
      ['-', 1],
      ['## A\n# Second deck title', 2],
      ['# One\n# Two', 2],
      ['# Deck\n\n## A\n- ok\n> quote', 5],
      ['  - nested', 1],
      ['## A\n  ## B', 2],
      [' # Deck', 1],
      ['- ', 1],
    ];
    expect(parseSlides('## A\n  - nested').ok).toBe(false);
    for (const [text, line] of cases) {
      const result = parseSlides(text);
      expect(result.ok, text).toBe(false);
      if (!result.ok) {
        expect(result.line, text).toBe(line);
        expect(result.error.length).toBeGreaterThan(0);
      }
    }
  });
});

describe('serializeSlides', () => {
  it('writes the canonical outline text', () => {
    expect(
      serializeSlides({ title: 'Deck', slides: [{ title: 'Slide 1', bullets: ['Point one'] }] }),
    ).toBe(STARTER);
  });

  it('handles empty decks, decks without a title, and slides without bullets', () => {
    expect(serializeSlides({ title: '', slides: [] })).toBe('');
    expect(serializeSlides({ title: 'Deck', slides: [] })).toBe('# Deck\n');
    expect(serializeSlides({ title: '', slides: [{ title: 'A', bullets: [] }] })).toBe('## A\n');
    expect(serializeSlides({ title: '', slides: [{ title: '', bullets: [] }] })).toBe('##\n');
  });

  it('drops empty bullet lines and trims spaces', () => {
    const text = serializeSlides({
      title: '  Deck  ',
      slides: [{ title: ' A ', bullets: ['a', '   ', '  b  '] }],
    });
    expect(text).toBe('# Deck\n\n## A\n\n- a\n- b\n');
    expect(expectOk(text)).toEqual({
      title: 'Deck',
      slides: [{ title: 'A', bullets: ['a', 'b'] }],
    });
  });

  it('round-trips clean decks', () => {
    const deck: SlideDeck = {
      title: 'Weekly sync',
      slides: [
        { title: 'Done', bullets: ['Shipped editor', 'Fixed tests'] },
        { title: 'Next', bullets: ['Audit'] },
        { title: 'Parking lot', bullets: [] },
      ],
    };
    expect(expectOk(serializeSlides(deck))).toEqual(deck);
  });
});

describe('deck helpers', () => {
  it('adds slides named with the next slide number', () => {
    const deck: SlideDeck = {
      title: 'Deck',
      slides: [
        { title: 'A', bullets: [] },
        { title: 'B', bullets: [] },
      ],
    };
    const next = addSlide(deck);
    expect(next.slides.map((s) => s.title)).toEqual(['A', 'B', 'Slide 3']);
    expect(next.slides[2].bullets).toEqual([]);
    expect(deck.slides).toHaveLength(2);
  });

  it('removes slides by index', () => {
    const deck: SlideDeck = {
      title: '',
      slides: [
        { title: 'A', bullets: [] },
        { title: 'B', bullets: [] },
      ],
    };
    expect(removeSlide(deck, 0).slides.map((s) => s.title)).toEqual(['B']);
    expect(removeSlide(deck, 9).slides).toHaveLength(2);
  });

  it('moves slides up and down and ignores out-of-range moves', () => {
    const deck: SlideDeck = {
      title: '',
      slides: [
        { title: 'A', bullets: [] },
        { title: 'B', bullets: [] },
        { title: 'C', bullets: [] },
      ],
    };
    expect(moveSlide(deck, 0, 1).slides.map((s) => s.title)).toEqual(['B', 'A', 'C']);
    expect(moveSlide(deck, 2, -1).slides.map((s) => s.title)).toEqual(['A', 'C', 'B']);
    expect(moveSlide(deck, 0, -1)).toBe(deck);
    expect(moveSlide(deck, 2, 1)).toBe(deck);
    expect(moveSlide(deck, 5, -1)).toBe(deck);
    expect(deck.slides.map((s) => s.title)).toEqual(['A', 'B', 'C']);
  });

  it('sets titles and bullets immutably', () => {
    const deck: SlideDeck = {
      title: 'Old',
      slides: [
        { title: 'A', bullets: ['x'] },
        { title: 'B', bullets: [] },
      ],
    };
    expect(setDeckTitle(deck, 'New').title).toBe('New');
    expect(setSlideTitle(deck, 1, 'B2').slides[1].title).toBe('B2');
    expect(setSlideBullets(deck, 0, ['x', 'y']).slides[0].bullets).toEqual(['x', 'y']);
    expect(setSlideBullets(deck, 0, ['x', 'y']).slides[1].bullets).toEqual([]);
    expect(deck).toEqual({
      title: 'Old',
      slides: [
        { title: 'A', bullets: ['x'] },
        { title: 'B', bullets: [] },
      ],
    });
  });

  it('duplicates a slide after the source with copied bullets', () => {
    const deck: SlideDeck = {
      title: 'Deck',
      slides: [
        { title: 'A', bullets: ['x', 'y'] },
        { title: '  ', bullets: [] },
      ],
    };
    const next = duplicateSlide(deck, 0);
    expect(next.slides).toEqual([
      { title: 'A', bullets: ['x', 'y'] },
      { title: 'A copy', bullets: ['x', 'y'] },
      { title: '  ', bullets: [] },
    ]);
    expect(next.slides[1].bullets).not.toBe(deck.slides[0].bullets);
    expect(duplicateSlide(deck, 1).slides[2].title).toBe('');
    expect(duplicateSlide(deck, 9)).toBe(deck);
    expect(deck.slides).toHaveLength(2);
  });

  it('adds, edits, moves, and removes bullets immutably', () => {
    const deck: SlideDeck = {
      title: 'Deck',
      slides: [
        { title: 'A', bullets: ['one', 'two'] },
        { title: 'B', bullets: ['stay'] },
      ],
    };
    expect(addBullet(deck, 0).slides[0].bullets).toEqual(['one', 'two', '']);
    expect(addBullet(deck, 0).slides[1].bullets).toEqual(['stay']);
    expect(setBullet(deck, 0, 1, 'TWO').slides[0].bullets).toEqual(['one', 'TWO']);
    expect(setBullet(deck, 5, 0, 'x')).toEqual(deck);
    expect(moveBullet(deck, 0, 0, 1).slides[0].bullets).toEqual(['two', 'one']);
    expect(moveBullet(deck, 0, 0, -1)).toBe(deck);
    expect(moveBullet(deck, 0, 1, 1)).toBe(deck);
    expect(moveBullet(deck, 4, 0, 1)).toBe(deck);
    expect(removeBullet(deck, 0, 0).slides[0].bullets).toEqual(['two']);
    expect(removeBullet(deck, 0, 9).slides[0].bullets).toEqual(['one', 'two']);
    expect(deck.slides[0].bullets).toEqual(['one', 'two']);
  });
});

describe('slide preview metadata', () => {
  it('resolves auto layouts and honors a view-only override', () => {
    const deck: SlideDeck = {
      title: 'Deck',
      slides: [
        { title: 'Cover', bullets: [] },
        { title: 'Agenda', bullets: ['one'] },
        { title: 'Break', bullets: [] },
        { title: 'Draft', bullets: ['  '] },
        { title: 'With words', bullets: ['a'] },
      ],
    };
    expect(resolveSlideLayout(deck, 0)).toBe('title');
    expect(resolveSlideLayout(deck, 1)).toBe('content');
    expect(resolveSlideLayout(deck, 2)).toBe('section');
    expect(resolveSlideLayout(deck, 3)).toBe('section');
    expect(resolveSlideLayout(deck, 1, 'section')).toBe('section');
    expect(resolveSlideLayout(deck, 0, 'content')).toBe('content');
    expect(resolveSlideLayout(deck, 9)).toBe('section');
    const onlyContent: SlideDeck = { title: '', slides: [{ title: 'A', bullets: ['b'] }] };
    expect(resolveSlideLayout(onlyContent, 0)).toBe('content');
  });

  it('lists unique themes with a valid default and lookup fallback', () => {
    expect(SLIDE_THEMES).toHaveLength(4);
    expect(new Set(SLIDE_THEMES.map((t) => t.id)).size).toBe(4);
    for (const theme of SLIDE_THEMES) {
      expect(theme.name.length).toBeGreaterThan(0);
      expect(theme.description.length).toBeGreaterThan(0);
    }
    expect(SLIDE_THEMES.some((t) => t.id === DEFAULT_SLIDE_THEME)).toBe(true);
    expect(slideTheme('ink').name).toBe('Ink');
    expect(slideTheme('missing').id).toBe(DEFAULT_SLIDE_THEME);
  });

  it('formats presenter time with minutes and an hour field when needed', () => {
    expect(formatSlideTimer(0)).toBe('00:00');
    expect(formatSlideTimer(5)).toBe('00:05');
    expect(formatSlideTimer(65)).toBe('01:05');
    expect(formatSlideTimer(3599)).toBe('59:59');
    expect(formatSlideTimer(3600)).toBe('1:00:00');
    expect(formatSlideTimer(3725)).toBe('1:02:05');
    expect(formatSlideTimer(-4)).toBe('00:00');
    expect(formatSlideTimer(Number.NaN)).toBe('00:00');
  });
});
