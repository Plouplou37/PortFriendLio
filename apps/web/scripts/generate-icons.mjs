/**
 * Renders the PNG app icons from the "PF" placeholder monogram (app/icon.svg):
 *
 * - public/icons/icon-192.png and icon-512.png: the rounded tile, for the web manifest.
 * - public/icons/icon-maskable-512.png: a full-bleed square with the glyph inside the
 *   central 80 % safe zone, so Android can crop it to any shape.
 * - app/apple-icon.png (180 px): full-bleed too, since iOS rounds the corners itself.
 *
 * Run `pnpm --filter web icons` after changing the monogram; the outputs are committed.
 * Lio's head replaces the monogram once the final artwork exists (docs/BRAND.md).
 */
import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';

import sharp from 'sharp';

const root = new URL('../', import.meta.url);
const path = (relative) => fileURLToPath(new URL(relative, root));

const RIVER_700 = '#1F5F9E';
const PAPER = '#FFFDF9';

/** The same strokes as src/shared/ui/monogram.tsx, centred on (32, 32) after scaling. */
function fullBleedIcon(glyphScale) {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <rect width="64" height="64" fill="${RIVER_700}"/>
  <g transform="translate(32 32) scale(${glyphScale}) translate(-32.5 -32)" fill="none"
     stroke="${PAPER}" stroke-width="6" stroke-linecap="round" stroke-linejoin="round">
    <path d="M15 47V17h8a7.5 7.5 0 0 1 0 15h-8"/>
    <path d="M40 47V17h10M40 32h7"/>
  </g>
</svg>`;
}

async function render(svg, size, output) {
  await sharp(Buffer.from(svg), { density: 72 * (size / 64) })
    .resize(size, size)
    .png({ compressionLevel: 9 })
    .toFile(path(output));
  console.log(`wrote ${output}`);
}

const tile = await readFile(path('app/icon.svg'), 'utf8');

await render(tile, 192, 'public/icons/icon-192.png');
await render(tile, 512, 'public/icons/icon-512.png');
await render(fullBleedIcon(0.8), 512, 'public/icons/icon-maskable-512.png');
await render(fullBleedIcon(0.9), 180, 'app/apple-icon.png');
