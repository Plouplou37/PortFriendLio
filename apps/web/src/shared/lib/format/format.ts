import type { AppLocale } from '@/shared/i18n';

/*
 * Display-only number formatting (ADR-0008: no money maths in the frontend).
 *
 * The API sends every amount, weight and rate as a decimal string such as "1234.56",
 * never as a JSON number, so it can't be rounded through a binary float. These helpers
 * keep that guarantee: they take strings, never numbers, and hand them straight to
 * Intl.NumberFormat, which formats a numeric string exactly (ECMA-402 "Intl.NumberFormat
 * v3"). No arithmetic happens here, and none may be added.
 *
 * Percentages are ratios: "0.064" is displayed as 6.4 %.
 */

/** Locale used for formatting each app locale: French as written in France, British English. */
const INTL_LOCALES = { fr: 'fr-FR', en: 'en-GB' } as const satisfies Record<AppLocale, string>;

/** U+2212, the typographic minus sign the brand uses for losses ("▼ −2.3 %"). */
export const MINUS_SIGN = '−';

const DECIMAL_STRING = /^-?\d+(?:\.\d+)?$/;

/** Whether a value is a plain decimal string as sent by the API ("1234.56", "-0.023"). */
export function isDecimalString(value: string): value is Intl.StringNumericLiteral {
  return DECIMAL_STRING.test(value);
}

function toDecimal(value: string): Intl.StringNumericLiteral {
  if (!isDecimalString(value)) {
    // A malformed value is a contract bug between the API and the UI: fail loudly
    // rather than display "NaN" next to someone's portfolio.
    throw new TypeError(
      `Expected a decimal string such as "1234.56", got ${JSON.stringify(value)}.`,
    );
  }
  return value;
}

const formatters = new Map<string, Intl.NumberFormat>();

function numberFormat(locale: AppLocale, options: Intl.NumberFormatOptions): Intl.NumberFormat {
  const key = `${locale}:${JSON.stringify(options)}`;
  let formatter = formatters.get(key);
  if (!formatter) {
    formatter = new Intl.NumberFormat(INTL_LOCALES[locale], options);
    formatters.set(key, formatter);
  }
  return formatter;
}

export interface PercentOptions {
  /** Digits after the decimal separator. Defaults to 1, as in "6.4 %". */
  fractionDigits?: number;
}

function percentOptions({ fractionDigits = 1 }: PercentOptions): Intl.NumberFormatOptions {
  return {
    style: 'percent',
    minimumFractionDigits: fractionDigits,
    maximumFractionDigits: fractionDigits,
  };
}

/** Formats an amount in euros: "1 234,56 €" in French, "€1,234.56" in English. */
export function formatEur(value: string, locale: AppLocale): string {
  return numberFormat(locale, { style: 'currency', currency: 'EUR' }).format(toDecimal(value));
}

/** Formats a ratio as a percentage without a sign: "0.064" → "6,4 %" / "6.4%". */
export function formatPercent(
  value: string,
  locale: AppLocale,
  options: PercentOptions = {},
): string {
  return numberFormat(locale, percentOptions(options)).format(toDecimal(value));
}

export type ChangeDirection = 'gain' | 'loss' | 'flat';

export interface FormattedChange {
  /** The signed percentage, e.g. "+6,4 %" or "−2,3 %" (with U+2212). */
  text: string;
  /**
   * Read from the displayed value, after rounding: "-0.0004" shows as "0.0 %" and is
   * "flat", so a value never looks like a loss while reading zero.
   */
  direction: ChangeDirection;
}

/** Formats a performance ratio with an explicit sign, for display by `<Change>`. */
export function formatChange(
  value: string,
  locale: AppLocale,
  options: PercentOptions = {},
): FormattedChange {
  const parts = numberFormat(locale, {
    ...percentOptions(options),
    signDisplay: 'exceptZero',
  }).formatToParts(toDecimal(value));

  let direction: ChangeDirection = 'flat';
  const text = parts
    .map((part) => {
      if (part.type === 'minusSign') {
        direction = 'loss';
        return MINUS_SIGN;
      }
      if (part.type === 'plusSign') {
        direction = 'gain';
      }
      return part.value;
    })
    .join('');

  return { text, direction };
}

const timeFormatters = new Map<AppLocale, Intl.DateTimeFormat>();

/**
 * Formats a time of day in the viewer's own time zone: "14:05:09" in both locales.
 * Call it in the browser only: on the server it would use the server's time zone.
 */
export function formatTime(date: Date, locale: AppLocale): string {
  let formatter = timeFormatters.get(locale);
  if (!formatter) {
    formatter = new Intl.DateTimeFormat(INTL_LOCALES[locale], { timeStyle: 'medium' });
    timeFormatters.set(locale, formatter);
  }
  return formatter.format(date);
}
