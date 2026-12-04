import { useLocale, useTranslations } from 'next-intl';

import { cn } from '@/shared/lib/cn';
import { formatPercent } from '@/shared/lib/format';
import { Change } from '@/shared/ui/change';

export interface TradeCardProps {
  author: string;
  account: 'PEA' | 'CTO';
  side: 'buy' | 'sell';
  instrument: string;
  /** Size of the trade as a decimal ratio of the author's portfolio: "0.03" is 3 %. */
  weight: string;
  /** Performance since the trade, as a decimal ratio. */
  performance: string;
  reason: string;
  note?: string;
  className?: string;
}

/**
 * A trade as friends see it: who, what, how much as a share of the portfolio, and why.
 * Never an amount (PRODUCT.md, "Weights, never amounts").
 */
export function TradeCard({
  author,
  account,
  side,
  instrument,
  weight,
  performance,
  reason,
  note,
  className,
}: TradeCardProps) {
  const t = useTranslations('Trade');
  const locale = useLocale();

  return (
    <article
      className={cn(
        'rounded-2xl border bg-card p-5 text-card-foreground shadow-lg shadow-primary/5',
        className,
      )}
    >
      <header className="flex items-center gap-3">
        <span
          aria-hidden="true"
          className="grid size-10 shrink-0 place-items-center rounded-full bg-secondary font-heading text-lg font-semibold text-secondary-foreground"
        >
          {author.charAt(0)}
        </span>
        <div className="min-w-0">
          <p className="truncate font-medium">{author}</p>
          <p className="text-sm text-muted-foreground">{account}</p>
        </div>
        <span
          className={cn(
            'ml-auto rounded-full px-2.5 py-1 text-xs font-semibold',
            side === 'buy' ? 'bg-primary/10 text-primary' : 'bg-brand-accent/10 text-brand-accent',
          )}
        >
          {t(side)}
        </span>
      </header>

      <p className="mt-5 font-heading text-xl font-semibold">{instrument}</p>
      <p className="text-sm text-muted-foreground">
        {t('ofPortfolio', { weight: formatPercent(weight, locale) })}
      </p>

      <dl className="mt-4 flex flex-wrap items-center gap-2 text-sm">
        <dt className="text-muted-foreground">{t('reason')}</dt>
        <dd className="rounded-full bg-secondary px-2.5 py-0.5 font-medium text-secondary-foreground">
          {reason}
        </dd>
      </dl>
      {note && <p className="mt-3 text-sm italic">{note}</p>}

      <footer className="mt-5 flex items-center justify-between border-t pt-4 text-sm">
        <span className="text-muted-foreground">{t('sinceTrade')}</span>
        <Change value={performance} className="text-base" />
      </footer>
    </article>
  );
}
