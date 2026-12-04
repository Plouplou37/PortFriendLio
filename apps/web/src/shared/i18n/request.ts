import { hasLocale } from 'next-intl';
import { getRequestConfig } from 'next-intl/server';

import type messages from '../../../messages/fr.json';

import { routing, type AppLocale } from './routing';

type Messages = typeof messages;

// French is the reference catalogue: English must provide every key it has, which the
// type below checks at compile time and src/shared/i18n/messages.test.ts at test time.
const loadMessages = {
  fr: () => import('../../../messages/fr.json'),
  en: () => import('../../../messages/en.json'),
} satisfies Record<AppLocale, () => Promise<{ default: Messages }>>;

// Loaded by the next-intl plugin (next.config.ts) for every server render.
export default getRequestConfig(async ({ requestLocale }) => {
  const requested = await requestLocale;
  const locale = hasLocale(routing.locales, requested) ? requested : routing.defaultLocale;

  return { locale, messages: (await loadMessages[locale]()).default };
});
