import {
  ArrowDownIcon,
  HandIcon,
  LockIcon,
  MessageCircleIcon,
  PercentIcon,
  UsersIcon,
} from 'lucide-react';
import type { Metadata } from 'next';
import { useTranslations } from 'next-intl';
import { getTranslations } from 'next-intl/server';

import { TradeCard } from '@/entities/trade';
import { getLocaleParam, Link, type LocaleParams } from '@/shared/i18n';
import { Button } from '@/shared/ui/button';

const PRINCIPLES = [
  { key: 'weights', Icon: PercentIcon },
  { key: 'reasons', Icon: MessageCircleIcon },
  { key: 'control', Icon: HandIcon },
  { key: 'private', Icon: LockIcon },
] as const;

export async function generateMetadata({ params }: LocaleParams): Promise<Metadata> {
  const t = await getTranslations({ locale: await getLocaleParam(params), namespace: 'Landing' });
  return { title: { absolute: `PortFriendLio · ${t('title')}` } };
}

export function LandingPage() {
  const t = useTranslations('Landing');

  return (
    <main id="main" tabIndex={-1} className="outline-none">
      <section className="relative isolate overflow-hidden">
        <div
          aria-hidden="true"
          className="absolute inset-0 -z-10 bg-[radial-gradient(70%_55%_at_15%_0%,var(--color-secondary),transparent),radial-gradient(45%_45%_at_95%_35%,color-mix(in_oklab,var(--color-illustration)_22%,transparent),transparent)]"
        />
        <div className="mx-auto grid max-w-5xl items-center gap-12 px-4 pt-12 pb-16 sm:px-6 md:grid-cols-[1.15fr_0.85fr] md:pt-20 md:pb-24">
          <div>
            <p className="inline-flex items-center gap-2 rounded-full border bg-card/80 px-3 py-1 text-sm font-medium text-muted-foreground">
              <UsersIcon aria-hidden="true" className="size-4 text-primary" />
              {t('eyebrow')}
            </p>
            <h1 className="mt-5 text-4xl leading-[1.05] font-semibold tracking-tight sm:text-5xl md:text-6xl">
              {t('title')}
            </h1>
            <p className="mt-5 max-w-xl text-lg text-muted-foreground">{t('lead')}</p>
            <div className="mt-8 flex flex-wrap gap-3">
              <Button asChild size="lg" className="rounded-full">
                <a href="#principles">
                  {t('primaryCta')}
                  <ArrowDownIcon aria-hidden="true" />
                </a>
              </Button>
              <Button asChild size="lg" variant="outline" className="rounded-full">
                <Link href="/status">{t('secondaryCta')}</Link>
              </Button>
            </div>
            <p className="mt-6 flex items-center gap-2 text-sm text-muted-foreground">
              <LockIcon aria-hidden="true" className="size-4 shrink-0" />
              {t('inviteOnly')}
            </p>
          </div>

          <figure aria-label={t('preview.label')} className="relative mx-auto w-full max-w-sm">
            <div
              aria-hidden="true"
              className="absolute -inset-2 -z-10 rotate-2 rounded-3xl bg-primary/10 sm:-inset-3 sm:rotate-3"
            />
            <TradeCard
              author="Camille"
              account="PEA"
              side="buy"
              instrument={t('preview.instrument')}
              weight="0.03"
              performance="0.064"
              reason={t('preview.reason')}
              note={t('preview.note')}
            />
            <figcaption className="mt-4 text-center text-xs text-muted-foreground">
              {t('preview.caption')}
            </figcaption>
          </figure>
        </div>
      </section>

      <section
        id="principles"
        aria-labelledby="principles-title"
        className="scroll-mt-16 border-t bg-card/50"
      >
        <div className="mx-auto max-w-5xl px-4 py-16 sm:px-6">
          <h2 id="principles-title" className="text-3xl font-semibold tracking-tight">
            {t('principles.title')}
          </h2>
          <ul className="mt-8 grid gap-4 sm:grid-cols-2">
            {PRINCIPLES.map(({ key, Icon }) => (
              <li key={key} className="rounded-2xl border bg-card p-5">
                <span className="grid size-10 place-items-center rounded-xl bg-secondary text-secondary-foreground">
                  <Icon aria-hidden="true" className="size-5" />
                </span>
                <h3 className="mt-4 text-lg font-semibold">{t(`principles.${key}.title`)}</h3>
                <p className="mt-1.5 text-muted-foreground">{t(`principles.${key}.body`)}</p>
              </li>
            ))}
          </ul>
        </div>
      </section>
    </main>
  );
}
