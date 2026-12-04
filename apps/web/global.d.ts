import type messages from './messages/fr.json';
import type { routing } from './src/shared/i18n/routing';

// Type-safe translations: an unknown key or a wrong locale is a compile error.
declare module 'next-intl' {
  interface AppConfig {
    Locale: (typeof routing.locales)[number];
    Messages: typeof messages;
  }
}
