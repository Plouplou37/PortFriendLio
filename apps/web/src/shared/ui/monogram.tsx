import type { SVGProps } from 'react';

import { cn } from '@/shared/lib/cn';

/**
 * Placeholder app icon: a "PF" monogram on a rounded tile, drawn with strokes so it
 * stays legible at 24 px. It takes the theme's primary colours, so it works on light
 * and dark backgrounds. Lio's head replaces it once the final artwork exists (BRAND.md).
 */
export function Monogram({ className, ...props }: SVGProps<SVGSVGElement>) {
  return (
    <svg
      viewBox="0 0 64 64"
      aria-hidden="true"
      focusable="false"
      className={cn('size-8 shrink-0', className)}
      {...props}
    >
      <rect width="64" height="64" rx="16" className="fill-primary" />
      <g
        fill="none"
        strokeWidth="6"
        strokeLinecap="round"
        strokeLinejoin="round"
        className="stroke-primary-foreground"
      >
        <path d="M15 47V17h8a7.5 7.5 0 0 1 0 15h-8" />
        <path d="M40 47V17h10M40 32h7" />
      </g>
    </svg>
  );
}
