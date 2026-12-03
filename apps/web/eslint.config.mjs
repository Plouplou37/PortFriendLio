import { defineConfig, globalIgnores } from 'eslint/config';
import nextCoreWebVitals from 'eslint-config-next/core-web-vitals';
import nextTypeScript from 'eslint-config-next/typescript';
import prettier from 'eslint-config-prettier/flat';
import jsxA11y from 'eslint-plugin-jsx-a11y';
import tseslint from 'typescript-eslint';

export default defineConfig([
  globalIgnores([
    '.next/**',
    'next-env.d.ts',
    'public/**',
    'playwright-report/**',
    'test-results/**',
  ]),

  // Next.js rules (React, hooks, import, core web vitals), which also register jsx-a11y.
  ...nextCoreWebVitals,
  ...nextTypeScript,

  // Accessibility: the strict jsx-a11y preset on top of the few rules Next enables.
  // Only the rules are taken: the plugin itself is already registered by Next's config.
  { rules: jsxA11y.flatConfigs.strict.rules },

  // Type-aware rules catch floating promises and unsafe `any` flows.
  {
    files: ['**/*.{ts,tsx,mts}'],
    extends: [tseslint.configs.recommendedTypeChecked],
    languageOptions: {
      parserOptions: { projectService: true, tsconfigRootDir: import.meta.dirname },
    },
    rules: {
      '@typescript-eslint/consistent-type-imports': 'error',
      '@typescript-eslint/no-misused-promises': [
        'error',
        { checksVoidReturn: { attributes: false } },
      ],
    },
  },
  {
    files: ['service-worker/**/*.ts'],
    languageOptions: {
      parserOptions: { projectService: false, project: './service-worker/tsconfig.json' },
    },
  },
  {
    files: ['**/*.{js,mjs}'],
    extends: [tseslint.configs.disableTypeChecked],
  },

  // Security: user content must never be injected as raw HTML (docs/THREAT_MODEL.md, web/T).
  {
    rules: {
      'react/no-danger': 'error',
      'no-restricted-syntax': [
        'error',
        {
          selector: "MemberExpression[property.name='innerHTML']",
          message: 'Do not write raw HTML: render text through React instead.',
        },
      ],
    },
  },

  // Formatting belongs to Prettier: turn off every stylistic rule that could disagree.
  prettier,
]);
