import { useTranslations } from 'next-intl';

import { Link } from '@/shared/i18n';
import { Monogram } from '@/shared/ui/monogram';

export function SiteFooter() {
  const t = useTranslations('Footer');

  return (
    <footer className="border-t bg-card/60">
      <div className="mx-auto flex max-w-5xl flex-col gap-6 px-4 py-8 text-sm text-muted-foreground sm:flex-row sm:items-start sm:justify-between sm:px-6">
        <div className="flex max-w-prose items-start gap-3">
          <Monogram className="mt-0.5 size-6" />
          <p>{t('disclaimer')}</p>
        </div>
        <nav aria-label={t('links')}>
          <ul>
            <li>
              <Link
                href="/status"
                className="font-medium text-foreground underline-offset-4 hover:underline"
              >
                {t('status')}
              </Link>
            </li>
          </ul>
        </nav>
      </div>
    </footer>
  );
}
