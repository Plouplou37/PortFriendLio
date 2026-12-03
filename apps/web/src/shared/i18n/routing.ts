import { defineRouting } from 'next-intl/routing';

export const routing = defineRouting({
  // French first: the app targets French investors (ADR-0014). English is for visitors.
  locales: ['fr', 'en'],
  defaultLocale: 'fr',
  // Every URL carries its locale (/fr/..., /en/...), so a shared link always opens
  // in the language it was shared in.
  localePrefix: 'always',
});

export type AppLocale = (typeof routing.locales)[number];
