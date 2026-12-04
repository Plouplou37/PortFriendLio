import { render, type RenderOptions, type RenderResult } from '@testing-library/react';
import { NextIntlClientProvider } from 'next-intl';
import type { ReactElement } from 'react';

import en from '../../../../messages/en.json';
import fr from '../../../../messages/fr.json';

import type { AppLocale } from '@/shared/i18n';

const MESSAGES = { fr, en } as const;

export interface RenderWithIntlOptions extends Omit<RenderOptions, 'wrapper'> {
  /** Defaults to French, the reference catalogue. */
  locale?: AppLocale;
}

/** Renders a component the way the app does: with the real messages of one locale. */
export function renderWithIntl(
  ui: ReactElement,
  { locale = 'fr', ...options }: RenderWithIntlOptions = {},
): RenderResult {
  return render(ui, {
    ...options,
    wrapper: ({ children }) => (
      <NextIntlClientProvider locale={locale} messages={MESSAGES[locale]} timeZone="Europe/Paris">
        {children}
      </NextIntlClientProvider>
    ),
  });
}
