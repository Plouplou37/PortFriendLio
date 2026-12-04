import type { Metadata } from 'next';
import { getTranslations } from 'next-intl/server';

import { routing } from '@/shared/i18n';
import { Monogram } from '@/shared/ui/monogram';

import { fontVariables } from './fonts';

import '../styles/globals.css';

export const rootNotFoundMetadata: Metadata = { title: 'PortFriendLio · 404' };

/**
 * The 404 for URLs outside any supported locale (e.g. /de/...), where no locale layout
 * exists to render the document. It speaks both languages, French first.
 */
export async function RootNotFound() {
  const translations = await Promise.all(
    routing.locales.map(async (locale) => ({
      locale,
      t: await getTranslations({ locale, namespace: 'NotFound' }),
    })),
  );

  return (
    <html lang={routing.defaultLocale} className={fontVariables}>
      <body className="grid min-h-dvh place-items-center px-4">
        <main className="flex max-w-md flex-col items-center py-16 text-center">
          <Monogram className="size-12" />
          {/* A number, so Inter rather than Fredoka (BRAND.md, Typography). */}
          <p
            aria-hidden="true"
            className="mt-6 font-sans text-6xl font-bold tracking-tight text-primary/25"
          >
            404
          </p>
          {translations.map(({ locale, t }, index) => (
            <section
              key={locale}
              lang={locale}
              className={index > 0 ? 'mt-8 border-t pt-8' : 'mt-4'}
            >
              {index === 0 ? (
                <h1 className="text-2xl font-semibold tracking-tight">{t('title')}</h1>
              ) : (
                <h2 className="text-2xl font-semibold tracking-tight">{t('title')}</h2>
              )}
              <p className="mt-2 text-muted-foreground">{t('body')}</p>
              {/* A plain link: there is no locale context here for the i18n <Link>. */}
              <a
                href={`/${locale}`}
                className="mt-4 inline-block font-medium text-primary underline-offset-4 hover:underline"
              >
                {t('home')}
              </a>
            </section>
          ))}
        </main>
      </body>
    </html>
  );
}
