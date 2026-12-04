import { ActivityIcon } from 'lucide-react';
import type { Metadata } from 'next';
import { useTranslations } from 'next-intl';
import { getTranslations } from 'next-intl/server';

import { getLocaleParam, type LocaleParams } from '@/shared/i18n';

import { ServiceStatusPanel } from './service-status-panel';

export async function generateMetadata({ params }: LocaleParams): Promise<Metadata> {
  const t = await getTranslations({ locale: await getLocaleParam(params), namespace: 'Status' });
  return { title: t('title'), description: t('description') };
}

export function StatusPage() {
  const t = useTranslations('Status');

  return (
    <main id="main" tabIndex={-1} className="outline-none">
      <div className="mx-auto max-w-2xl px-4 pt-12 pb-20 sm:px-6 md:pt-16">
        <span className="grid size-12 place-items-center rounded-2xl bg-secondary text-secondary-foreground">
          <ActivityIcon aria-hidden="true" className="size-6" />
        </span>
        <h1 className="mt-5 text-3xl font-semibold tracking-tight sm:text-4xl">{t('title')}</h1>
        <p className="mt-3 text-lg text-muted-foreground">{t('description')}</p>
        <div className="mt-8">
          <ServiceStatusPanel />
        </div>
      </div>
    </main>
  );
}
