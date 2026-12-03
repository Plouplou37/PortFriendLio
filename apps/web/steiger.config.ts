import fsd from '@feature-sliced/steiger-plugin';
import { defineConfig } from 'steiger';

export default defineConfig([
  ...fsd.configs.recommended,
  {
    rules: {
      // This rule asks to merge a slice into its only consumer. In a walking skeleton
      // almost every slice has a single consumer for now (the header is the only place
      // that switches locale or theme), but each one is a real, reusable unit that the
      // next screens will also use. Revisit once the first product features land.
      'fsd/insignificant-slice': 'off',
    },
  },
]);
