import { useTranslations } from 'next-intl';

import { LocaleSwitcher } from '@/features/switch-locale';
import { ThemeToggle } from '@/features/toggle-theme';
import { Link } from '@/shared/i18n';
import { Monogram } from '@/shared/ui/monogram';
import { Wordmark } from '@/shared/ui/wordmark';

export function SiteHeader() {
  const t = useTranslations('Common');

  return (
    <header className="sticky top-0 z-40 border-b border-border/70 bg-background/85 backdrop-blur-md">
      <div className="mx-auto flex h-16 max-w-5xl items-center gap-3 px-4 sm:px-6">
        <Link
          href="/"
          aria-label={t('homeLink')}
          className="-m-1 flex items-center gap-2.5 rounded-xl p-1 focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:outline-none"
        >
          <Monogram />
          <Wordmark className="hidden text-lg min-[380px]:inline" />
        </Link>
        <div className="ml-auto flex items-center gap-2">
          <LocaleSwitcher />
          <ThemeToggle />
        </div>
      </div>
    </header>
  );
}
