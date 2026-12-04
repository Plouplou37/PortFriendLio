import type { Metadata, Viewport } from 'next';
import { headers } from 'next/headers';
import { NextIntlClientProvider } from 'next-intl';
import { getTranslations } from 'next-intl/server';
import type { ReactNode } from 'react';

import { getLocaleParam, type LocaleParams } from '@/shared/i18n';
import { SiteFooter } from '@/widgets/site-footer';
import { SiteHeader } from '@/widgets/site-header';

import { AppProviders } from './app-providers';
import { NONCE_HEADER } from '../security/content-security-policy';

import { fontVariables } from './fonts';

import '../styles/globals.css';

export async function generateMetadata({ params }: LocaleParams): Promise<Metadata> {
  const locale = await getLocaleParam(params);
  const t = await getTranslations({ locale, namespace: 'Metadata' });

  return {
    title: { template: '%s · PortFriendLio', default: 'PortFriendLio' },
    description: t('description'),
    applicationName: 'PortFriendLio',
    appleWebApp: { title: 'PortFriendLio', statusBarStyle: 'default' },
    formatDetection: { telephone: false },
  };
}

export const viewport: Viewport = {
  themeColor: [
    { media: '(prefers-color-scheme: light)', color: '#FBF6EE' },
    { media: '(prefers-color-scheme: dark)', color: '#0E1726' },
  ],
  colorScheme: 'light dark',
};

interface LocaleLayoutProps extends LocaleParams {
  children: ReactNode;
}

/** The document for every localized page: <html lang>, providers, header and footer. */
export async function LocaleLayout({ children, params }: LocaleLayoutProps) {
  const locale = await getLocaleParam(params);
  // Set by proxy.ts for each request. Reading it also makes every page render per
  // request, which a nonce-based CSP requires (a static page can't carry a fresh nonce).
  const nonce = (await headers()).get(NONCE_HEADER) ?? undefined;
  const t = await getTranslations({ locale, namespace: 'Common' });

  return (
    // next-themes sets the theme class before React hydrates, hence suppressHydrationWarning.
    <html lang={locale} suppressHydrationWarning className={fontVariables}>
      <body className="flex min-h-dvh flex-col">
        <NextIntlClientProvider>
          <AppProviders nonce={nonce}>
            <a
              href="#main"
              className="sr-only rounded-full bg-primary px-4 py-2 font-medium text-primary-foreground focus:not-sr-only focus:fixed focus:top-3 focus:left-3 focus:z-50"
            >
              {t('skipToContent')}
            </a>
            <SiteHeader />
            <div className="flex-1">{children}</div>
            <SiteFooter />
          </AppProviders>
        </NextIntlClientProvider>
      </body>
    </html>
  );
}
