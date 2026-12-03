// Generates src/schema.ts from openapi.json, or with --check fails when the committed
// file is out of date (run by `pnpm lint`, so a stale client can't be merged).
import { readFile, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';

import openapiTS, { astToString } from 'openapi-typescript';
import { format, resolveConfig } from 'prettier';

const specUrl = new URL('../openapi.json', import.meta.url);
const outputPath = fileURLToPath(new URL('../src/schema.ts', import.meta.url));

const header = `/**
 * Generated from openapi.json by scripts/generate.mjs. Do not edit by hand:
 * run \`pnpm --filter @portfriendlio/api-client generate\` instead.
 */

`;

const ast = await openapiTS(specUrl, { exportType: false, alphabetize: true });
const prettierConfig = (await resolveConfig(outputPath)) ?? {};
const generated = await format(header + astToString(ast), {
  ...prettierConfig,
  filepath: outputPath,
});

if (process.argv.includes('--check')) {
  const committed = await readFile(outputPath, 'utf8').catch(() => '');
  if (committed !== generated) {
    console.error(
      'src/schema.ts is out of date with openapi.json.\n' +
        'Run `pnpm --filter @portfriendlio/api-client generate` and commit the result.',
    );
    process.exit(1);
  }
  console.log('src/schema.ts is up to date with openapi.json.');
} else {
  await writeFile(outputPath, generated);
  console.log(`Wrote ${outputPath}`);
}
