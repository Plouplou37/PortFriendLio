// @vitest-environment node
import { readFileSync } from 'node:fs';

import { describe, expect, it } from 'vitest';

/*
 * WCAG 2.2 contrast for every text and background pair the components use, in both
 * themes. It reads the real tokens from globals.css, so a palette change that hurts
 * legibility fails here before anyone ships it.
 */

const css = readFileSync(new URL('./globals.css', import.meta.url), 'utf8').replace(
  /\/\*[\s\S]*?\*\//g,
  '',
);

/** The custom properties declared in the first rule matching `selector`. */
function declarations(selector: string): Map<string, string> {
  const start = css.indexOf(`\n${selector} {`);
  if (start === -1) throw new Error(`No "${selector}" rule in globals.css`);
  const block = css.slice(start, css.indexOf('}', start));
  return new Map(
    [...block.matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)].map(([, name, value]) => [
      name!,
      value!.trim(),
    ]),
  );
}

const light = declarations(':root');
// The dark theme overrides some tokens and inherits the rest from :root.
const dark = new Map([...light, ...declarations('.dark')]);

/** Resolves var() references down to a hex colour. */
function resolve(theme: Map<string, string>, token: string): string {
  let value = theme.get(token);
  for (let depth = 0; value?.startsWith('var('); depth++) {
    if (depth > 10) throw new Error(`Circular reference in ${token}`);
    value = theme.get(value.slice(4, -1).trim());
  }
  if (!value || !/^#[\da-f]{6}$/i.test(value)) {
    throw new Error(`${token} does not resolve to a #rrggbb colour (got ${value})`);
  }
  return value;
}

/** WCAG relative luminance of a #rrggbb colour. */
function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((start) => {
    const channel = parseInt(hex.slice(start, start + 2), 16) / 255;
    return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!;
}

function contrast(foreground: string, background: string): number {
  const [lighter, darker] = [luminance(foreground), luminance(background)].sort((a, b) => b - a);
  return (lighter! + 0.05) / (darker! + 0.05);
}

/** [text token, background token]: body text needs 4.5:1 (WCAG 1.4.3, level AA). */
const TEXT_PAIRS = [
  ['--foreground', '--background'],
  ['--card-foreground', '--card'],
  ['--popover-foreground', '--popover'],
  ['--primary-foreground', '--primary'],
  ['--secondary-foreground', '--secondary'],
  ['--accent-foreground', '--accent'],
  ['--destructive-foreground', '--destructive'],
  ['--muted-foreground', '--background'],
  ['--muted-foreground', '--card'],
  ['--muted-foreground', '--muted'],
  ['--primary', '--background'],
  ['--primary', '--card'],
  ['--brand-accent', '--background'],
  ['--brand-accent', '--card'],
  ['--gain', '--background'],
  ['--gain', '--card'],
  ['--loss', '--background'],
  ['--loss', '--card'],
] as const;

describe.each([
  ['light', light],
  ['dark', dark],
] as const)('%s theme', (_name, theme) => {
  it.each(TEXT_PAIRS)('%s on %s has a contrast of at least 4.5:1', (text, background) => {
    const ratio = contrast(resolve(theme, text), resolve(theme, background));
    expect(ratio).toBeGreaterThanOrEqual(4.5);
  });

  it('keeps focus rings visible against the page (3:1, WCAG 1.4.11)', () => {
    expect(contrast(resolve(theme, '--ring'), resolve(theme, '--background'))).toBeGreaterThan(3);
  });
});

describe('contrast()', () => {
  it('matches the WCAG reference values', () => {
    expect(contrast('#000000', '#ffffff')).toBeCloseTo(21, 5);
    expect(contrast('#777777', '#ffffff')).toBeCloseTo(4.48, 2);
  });
});
