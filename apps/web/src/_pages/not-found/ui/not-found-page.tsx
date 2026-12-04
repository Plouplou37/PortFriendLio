import { HouseIcon } from 'lucide-react';
import { useTranslations } from 'next-intl';

import { Link } from '@/shared/i18n';
import { Button } from '@/shared/ui/button';

/** The localized 404, shown inside the site layout for any unknown /fr/… or /en/… page. */
export function NotFoundPage() {
  const t = useTranslations('NotFound');

  return (
    <main id="main" tabIndex={-1} className="outline-none">
      <div className="mx-auto flex max-w-xl flex-col items-center px-4 py-20 text-center sm:px-6 md:py-28">
        {/* A number, so Inter rather than Fredoka (BRAND.md, Typography). */}
        <p
          aria-hidden="true"
          className="font-sans text-7xl font-bold tracking-tight text-primary/25 tabular-nums"
        >
          404
        </p>
        <h1 className="mt-4 text-3xl font-semibold tracking-tight">{t('title')}</h1>
        <p className="mt-3 text-lg text-muted-foreground">{t('body')}</p>
        <Button asChild size="lg" className="mt-8 rounded-full">
          <Link href="/">
            <HouseIcon aria-hidden="true" />
            {t('home')}
          </Link>
        </Button>
      </div>
    </main>
  );
}
