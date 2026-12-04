'use client';

import type { UseQueryResult } from '@tanstack/react-query';
import {
  CircleAlertIcon,
  CircleCheckIcon,
  DatabaseIcon,
  LoaderCircleIcon,
  RefreshCwIcon,
  ServerIcon,
  type LucideIcon,
} from 'lucide-react';
import { useLocale, useTranslations } from 'next-intl';

import { cn } from '@/shared/lib/cn';
import { formatTime } from '@/shared/lib/format';
import { Button } from '@/shared/ui/button';

import { ApiRequestError, useApiLiveness, useApiReadiness } from '../api/service-health';

export type ServiceState = 'checking' | 'ok' | 'unreachable' | 'unavailable';

/**
 * Maps a health query to what the page shows. "unavailable" means the API answered
 * 503: it is up, but its database is not. Any other failure means it couldn't be reached.
 */
function stateOf(query: UseQueryResult): ServiceState {
  if (query.isPending) return 'checking';
  if (query.isError) {
    return query.error instanceof ApiRequestError && query.error.status === 503
      ? 'unavailable'
      : 'unreachable';
  }
  return 'ok';
}

// Rule B2 (BRAND.md): green and red mean performance only, so health uses the primary
// colour with a check for "ok" and the wood accent with an alert sign for problems.
// The state is always written out in words as well.
const APPEARANCE: Record<ServiceState, { Icon: LucideIcon; className: string }> = {
  checking: { Icon: LoaderCircleIcon, className: 'text-muted-foreground [&>svg]:animate-spin' },
  ok: { Icon: CircleCheckIcon, className: 'text-primary' },
  unreachable: { Icon: CircleAlertIcon, className: 'text-brand-accent' },
  unavailable: { Icon: CircleAlertIcon, className: 'text-brand-accent' },
};

interface ServiceRowProps {
  testId: string;
  label: string;
  Icon: LucideIcon;
  state: ServiceState;
  detail?: string;
}

function ServiceRow({ testId, label, Icon, state, detail }: ServiceRowProps) {
  const t = useTranslations('Status.state');
  const { Icon: StateIcon, className } = APPEARANCE[state];

  return (
    <div className="flex items-center gap-4 px-5 py-4">
      <dt className="flex min-w-0 items-center gap-3">
        <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-secondary text-secondary-foreground">
          <Icon aria-hidden="true" className="size-5" />
        </span>
        <span className="min-w-0">
          <span className="block font-medium">{label}</span>
          {detail && <span className="block text-sm text-muted-foreground">{detail}</span>}
        </span>
      </dt>
      <dd
        data-testid={testId}
        data-state={state}
        className={cn('ml-auto flex shrink-0 items-center gap-2 font-semibold', className)}
      >
        <StateIcon aria-hidden="true" className="size-5" />
        {t(state)}
      </dd>
    </div>
  );
}

/** Live health of the API and its database, checked from the browser every 30 seconds. */
export function ServiceStatusPanel() {
  const t = useTranslations('Status');
  const locale = useLocale();
  const liveness = useApiLiveness();
  const readiness = useApiReadiness();

  const isFetching = liveness.isFetching || readiness.isFetching;
  const lastCheckedAt = Math.max(
    liveness.dataUpdatedAt,
    liveness.errorUpdatedAt,
    readiness.dataUpdatedAt,
    readiness.errorUpdatedAt,
  );

  const refresh = () => {
    void liveness.refetch();
    void readiness.refetch();
  };

  return (
    <section
      aria-labelledby="service-status-title"
      className="overflow-hidden rounded-2xl border bg-card text-card-foreground shadow-lg shadow-primary/5"
    >
      <h2 id="service-status-title" className="sr-only">
        {t('title')}
      </h2>
      <dl aria-live="polite" aria-busy={isFetching} className="divide-y">
        <ServiceRow
          testId="status-api"
          label={t('api')}
          Icon={ServerIcon}
          state={stateOf(liveness)}
          detail={liveness.data && t('version', { version: liveness.data.version })}
        />
        <ServiceRow
          testId="status-database"
          label={t('database')}
          Icon={DatabaseIcon}
          state={stateOf(readiness)}
        />
      </dl>
      <div className="flex flex-col gap-3 border-t bg-muted/50 px-5 py-4 text-sm text-muted-foreground sm:flex-row sm:items-center sm:justify-between">
        <p className="min-h-5 tabular-nums">
          {lastCheckedAt > 0 &&
            t('lastChecked', { time: formatTime(new Date(lastCheckedAt), locale) })}
        </p>
        <Button
          type="button"
          variant="outline"
          className="rounded-full"
          onClick={refresh}
          disabled={isFetching}
        >
          <RefreshCwIcon aria-hidden="true" className={cn(isFetching && 'animate-spin')} />
          {t('refresh')}
        </Button>
      </div>
    </section>
  );
}
