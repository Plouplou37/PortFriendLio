import { describe, expect, it } from 'vitest';

import {
  formatChange,
  formatEur,
  formatPercent,
  formatTime,
  isDecimalString,
  MINUS_SIGN,
} from './format';

// French uses non-breaking spaces (U+00A0 or U+202F, depending on the ICU version) as the
// group separator and before "%" and "€", so a number never wraps across two lines.
const NBSP = '[  ]';

describe('formatEur', () => {
  it('formats euros the French way', () => {
    expect(formatEur('1234.56', 'fr')).toMatch(new RegExp(`^1${NBSP}234,56${NBSP}€$`));
  });

  it('formats euros the British way', () => {
    expect(formatEur('1234.56', 'en')).toBe('€1,234.56');
  });

  it('formats negative amounts', () => {
    expect(formatEur('-0.5', 'en')).toBe('-€0.50');
  });

  it('formats large amounts exactly, with no float rounding', () => {
    // As a JavaScript number this value would become 12345678901234568.
    expect(formatEur('12345678901234567.89', 'en')).toBe('€12,345,678,901,234,567.89');
  });

  it('rounds half away from zero to the cent', () => {
    expect(formatEur('0.125', 'en')).toBe('€0.13');
    expect(formatEur('-0.125', 'en')).toBe('-€0.13');
  });
});

describe('formatPercent', () => {
  it('formats a ratio as a percentage with one decimal by default', () => {
    expect(formatPercent('0.064', 'en')).toBe('6.4%');
    expect(formatPercent('0.064', 'fr')).toMatch(new RegExp(`^6,4${NBSP}%$`));
  });

  it('honours the requested number of decimals', () => {
    expect(formatPercent('0.12345', 'en', { fractionDigits: 2 })).toBe('12.35%');
    expect(formatPercent('0.4', 'en', { fractionDigits: 0 })).toBe('40%');
  });

  it('keeps exact decimal semantics where floats drift', () => {
    // 0.1 + 0.2 is 0.30000000000000004 in floating point; the string is formatted as is.
    expect(formatPercent('0.30000000000000004', 'en', { fractionDigits: 0 })).toBe('30%');
    expect(formatPercent('0.0005', 'en')).toBe('0.1%');
  });
});

describe('formatChange', () => {
  it('marks a gain with a plus sign', () => {
    expect(formatChange('0.064', 'en')).toEqual({ text: '+6.4%', direction: 'gain' });
  });

  it('marks a loss with a true minus sign (U+2212), not a hyphen', () => {
    const { text, direction } = formatChange('-0.023', 'fr');
    expect(direction).toBe('loss');
    expect(text).toMatch(new RegExp(`^${MINUS_SIGN}2,3${NBSP}%$`));
    expect(text).not.toContain('-');
  });

  it('shows zero without a sign or a direction', () => {
    expect(formatChange('0', 'en')).toEqual({ text: '0.0%', direction: 'flat' });
  });

  it('reads the direction after rounding, so a rounded zero is never a loss', () => {
    expect(formatChange('-0.0004', 'en')).toEqual({ text: '0.0%', direction: 'flat' });
    expect(formatChange('0.00049', 'en')).toEqual({ text: '0.0%', direction: 'flat' });
  });
});

describe('decimal string validation', () => {
  it('accepts the API decimal format', () => {
    for (const value of ['0', '12', '-12', '1234.56', '-0.023']) {
      expect(isDecimalString(value)).toBe(true);
    }
  });

  it.each(['', 'abc', '1e3', '1,5', ' 1', '1.', '.5', 'NaN', 'Infinity', '0x10'])(
    'rejects %j',
    (value) => {
      expect(isDecimalString(value)).toBe(false);
      expect(() => formatEur(value, 'en')).toThrow(TypeError);
    },
  );
});

describe('formatTime', () => {
  // A local time, so the expectation holds in any time zone the tests run in.
  const afternoon = new Date(2026, 11, 4, 14, 5, 9);

  it.each(['fr', 'en'] as const)('shows a 24-hour time with seconds in "%s"', (locale) => {
    expect(formatTime(afternoon, locale)).toBe('14:05:09');
  });
});
