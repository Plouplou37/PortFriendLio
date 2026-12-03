'use client';

import { useLocale, useTranslations } from 'next-intl';

import { Link, routing, usePathname } from '@/shared/i18n';
import { cn } from '@/shared/lib/cn';

/**
 * Switches language by linking to the same page in the other locale. Plain links work
 * without JavaScript and tell search engines about each translation.
 */
export function LocaleSwitcher({ className }: { className?: string }) {
  const t = useTranslations('LocaleSwitcher');
  const currentLocale = useLocale();
  const pathname = usePathname();

  return (
    <nav aria-label={t('label')} className={className}>
      <ul className="flex items-center rounded-full border bg-card p-0.5 text-sm font-semibold">
        {routing.locales.map((locale) => {
          const isCurrent = locale === currentLocale;
          return (
            <li key={locale}>
              <Link
                href={pathname}
                locale={locale}
                hrefLang={locale}
                lang={locale}
                aria-label={t(locale)}
                aria-current={isCurrent ? 'true' : undefined}
                className={cn(
                  'inline-flex h-8 min-w-10 items-center justify-center rounded-full px-2.5 uppercase transition-colors',
                  isCurrent
                    ? 'bg-primary text-primary-foreground'
                    : 'text-muted-foreground hover:text-foreground',
                )}
              >
                {locale}
              </Link>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
