import { defineConfig, globalIgnores } from 'eslint/config';
import nextCoreWebVitals from 'eslint-config-next/core-web-vitals';
import nextTypeScript from 'eslint-config-next/typescript';
import prettier from 'eslint-config-prettier/flat';
import jsxA11y from 'eslint-plugin-jsx-a11y';
import tseslint from 'typescript-eslint';

// Security: user content must never be injected as raw HTML (docs/THREAT_MODEL.md, web).
const noRawHtml = {
  selector: "MemberExpression[property.name='innerHTML']",
  message: 'Do not write raw HTML: render text through React instead.',
};

// Rule B2 (docs/BRAND.md): green and red mean performance and nothing else, and never on
// their own. Only <Change> (src/shared/ui/change.tsx) may use the gain and loss colours.
const PERFORMANCE_COLOUR = String.raw`/\b(?:text|bg|border|fill|stroke|ring|outline|decoration|from|via|to)-(?:gain|loss)\b/`;
const performanceColourMessage =
  'The gain and loss colours are reserved for <Change>, which pairs them with an arrow and a sign (BRAND.md, rule B2).';
const noPerformanceColours = [
  { selector: `Literal[value=${PERFORMANCE_COLOUR}]`, message: performanceColourMessage },
  {
    selector: `TemplateElement[value.raw=${PERFORMANCE_COLOUR}]`,
    message: performanceColourMessage,
  },
];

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

  // Type-aware rules catch floating promises and unsafe `any` flows. The project service
  // also finds service-worker/tsconfig.json for the service worker.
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
    files: ['**/*.{js,mjs}'],
    extends: [tseslint.configs.disableTypeChecked],
  },

  {
    rules: {
      'react/no-danger': 'error',
      'no-restricted-syntax': ['error', noRawHtml, ...noPerformanceColours],
    },
  },
  {
    files: ['src/shared/ui/change.tsx', 'src/shared/ui/change.test.tsx'],
    rules: { 'no-restricted-syntax': ['error', noRawHtml] },
  },

  // Formatting belongs to Prettier: turn off every stylistic rule that could disagree.
  prettier,
]);
