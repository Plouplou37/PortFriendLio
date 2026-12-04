import { useLocale, useTranslations } from 'next-intl';

import { cn } from '@/shared/lib/cn';
import { formatChange, type ChangeDirection, type PercentOptions } from '@/shared/lib/format';

const ARROWS: Record<ChangeDirection, string> = { gain: '▲', loss: '▼', flat: '' };

const COLOURS: Record<ChangeDirection, string> = {
  gain: 'text-gain',
  loss: 'text-loss',
  flat: 'text-muted-foreground',
};

export interface ChangeProps extends PercentOptions {
  /** The performance as a decimal ratio string from the API: "0.064" is +6.4 %. */
  value: string;
  className?: string;
}

/**
 * The only way to show a gain or a loss (BRAND.md, rule B2).
 *
 * Green and red are reserved for performance and never carry the meaning alone: every
 * gain shows "▲ +", every loss "▼ −", and screen readers hear the direction in words.
 * ESLint forbids the gain and loss colours anywhere else.
 */
export function Change({ value, fractionDigits, className }: ChangeProps) {
  const locale = useLocale();
  const t = useTranslations('Change');
  const { text, direction } = formatChange(value, locale, { fractionDigits });

  return (
    <span
      data-direction={direction}
      className={cn(
        'inline-flex items-baseline gap-1 font-medium whitespace-nowrap tabular-nums',
        COLOURS[direction],
        className,
      )}
    >
      {ARROWS[direction] && (
        <span aria-hidden="true" className="text-[0.75em]">
          {ARROWS[direction]}
        </span>
      )}
      <span className="sr-only">{t(direction)} </span>
      {text}
    </span>
  );
}
