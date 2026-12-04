import { cn } from '@/shared/lib/cn';

/**
 * The PortFriendLio wordmark: one word, "Friend" in the wood accent (BRAND.md).
 * A brand name, so it is not translated.
 */
export function Wordmark({ className }: { className?: string }) {
  return (
    <span className={cn('font-heading font-semibold tracking-tight', className)}>
      Port<span className="text-brand-accent">Friend</span>Lio
    </span>
  );
}
