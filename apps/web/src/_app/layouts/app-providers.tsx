'use client';

import { SerwistProvider } from '@serwist/turbopack/react';
import { QueryClientProvider } from '@tanstack/react-query';
import { ThemeProvider } from 'next-themes';
import { useState, type ReactNode } from 'react';

import { makeQueryClient } from '@/shared/api';

// A module constant: SerwistProvider registers again whenever this object changes.
const SERVICE_WORKER_OPTIONS: RegistrationOptions = { scope: '/' };

/**
 * The nonce the current document's CSP accepts.
 *
 * On the server it is this request's nonce. In the browser it must stay the nonce of the
 * page that was loaded: a client-side navigation fetches the next page's data with a new
 * nonce, but the policy in force is still the first one. Browsers hide the nonce
 * attribute from the DOM, yet keep it readable as the `nonce` property of each element.
 */
function useDocumentNonce(requestNonce: string | undefined): string | undefined {
  const [nonce] = useState(() =>
    typeof document === 'undefined'
      ? requestNonce
      : document.querySelector<HTMLScriptElement>('script[nonce]')?.nonce || requestNonce,
  );
  return nonce;
}

interface AppProvidersProps {
  /** This request's CSP nonce, for the inline script next-themes runs before hydration. */
  nonce: string | undefined;
  children: ReactNode;
}

export function AppProviders({ nonce: requestNonce, children }: AppProvidersProps) {
  // One client per browser tab, created once (never shared between server requests).
  const [queryClient] = useState(makeQueryClient);
  const nonce = useDocumentNonce(requestNonce);

  return (
    <SerwistProvider
      swUrl="/serwist/sw.js"
      options={SERVICE_WORKER_OPTIONS}
      // A service worker in development would serve stale code after every edit.
      disable={process.env.NODE_ENV !== 'production'}
      // Never push visited pages into the cache: they will hold private data (sw.ts).
      cacheOnNavigation={false}
      reloadOnOnline={false}
    >
      <ThemeProvider
        attribute="class"
        defaultTheme="system"
        enableSystem
        // Briefly disables CSS transitions while the theme changes, through a <style>
        // element that carries the nonce above.
        disableTransitionOnChange
        nonce={nonce}
      >
        <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
      </ThemeProvider>
    </SerwistProvider>
  );
}
