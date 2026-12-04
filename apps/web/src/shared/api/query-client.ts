import { QueryClient } from '@tanstack/react-query';

/** One QueryClient per browser tab, created by the app providers. */
export function makeQueryClient(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: {
        staleTime: 30_000,
        // A failed request is retried once; the API is the source of truth and a long
        // retry loop would hide outages from the person looking at the screen.
        retry: 1,
      },
    },
  });
}
