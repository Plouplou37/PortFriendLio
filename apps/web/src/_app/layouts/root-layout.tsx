import type { ReactNode } from 'react';

/**
 * Next.js requires a root layout, but the document (<html lang>) depends on the locale,
 * so app/[locale]/layout.tsx renders it. This one only passes its children through.
 */
export function RootLayout({ children }: { children: ReactNode }) {
  return children;
}
