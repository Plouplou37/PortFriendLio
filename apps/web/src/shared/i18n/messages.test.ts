import { describe, expect, it } from 'vitest';

import en from '../../../messages/en.json';
import fr from '../../../messages/fr.json';

import { routing } from './routing';

type Catalogue = { [key: string]: string | Catalogue };

/** Flattens a catalogue to { "Landing.title": "...", ... }. */
function flatten(catalogue: Catalogue, prefix = ''): Map<string, string> {
  const entries = new Map<string, string>();
  for (const [key, value] of Object.entries(catalogue)) {
    const path = prefix ? `${prefix}.${key}` : key;
    if (typeof value === 'string') {
      entries.set(path, value);
    } else {
      for (const [nested, text] of flatten(value, path)) entries.set(nested, text);
    }
  }
  return entries;
}

/** The ICU arguments a message expects, e.g. "{weight} du portefeuille" → ["weight"]. */
function argumentsOf(message: string): string[] {
  return [...message.matchAll(/\{\s*(\w+)/g)].map((match) => match[1]!).sort();
}

const catalogues: Record<string, Map<string, string>> = { fr: flatten(fr), en: flatten(en) };

describe('message catalogues', () => {
  it('has one catalogue per supported locale', () => {
    expect(Object.keys(catalogues).sort()).toEqual([...routing.locales].sort());
  });

  it.each(routing.locales)('"%s" has exactly the same keys as French', (locale) => {
    expect([...catalogues[locale]!.keys()].sort()).toEqual([...catalogues.fr!.keys()].sort());
  });

  it.each(routing.locales)('"%s" has no empty message', (locale) => {
    for (const [key, message] of catalogues[locale]!) {
      expect(message.trim(), key).not.toBe('');
    }
  });

  it('uses the same ICU arguments in every locale', () => {
    for (const [key, message] of catalogues.fr!) {
      expect(argumentsOf(catalogues.en!.get(key) ?? ''), key).toEqual(argumentsOf(message));
    }
  });
});
