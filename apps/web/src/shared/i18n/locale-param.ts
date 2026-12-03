import { hasLocale } from 'next-intl';
import { notFound } from 'next/navigation';

import { routing, type AppLocale } from './routing';

/** Reads the [locale] route segment, answering 404 for a locale the app doesn't support. */
export async function getLocaleParam(params: Promise<{ locale: string }>): Promise<AppLocale> {
  const { locale } = await params;
  if (!hasLocale(routing.locales, locale)) notFound();
  return locale;
}

/** Props Next.js passes to pages and layouts under app/[locale]. */
export interface LocaleParams {
  params: Promise<{ locale: string }>;
}
