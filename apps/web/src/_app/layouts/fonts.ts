import localFont from 'next/font/local';

// Self-hosted variable fonts from @fontsource-variable: visitors' browsers never contact
// a third-party font CDN (BRAND.md, Typography). The "latin" subset covers French,
// including the euro sign, U+2212 (minus) and the narrow no-break space.

/** Inter: interface text and every number. */
export const inter = localFont({
  src: '../../../node_modules/@fontsource-variable/inter/files/inter-latin-wght-normal.woff2',
  variable: '--font-inter',
  weight: '100 900',
  display: 'swap',
});

/** Fredoka: headings only, never numbers. */
export const fredoka = localFont({
  src: '../../../node_modules/@fontsource-variable/fredoka/files/fredoka-latin-wght-normal.woff2',
  variable: '--font-fredoka',
  weight: '300 700',
  display: 'swap',
});

/** Classes that define the font variables, for the <html> element. */
export const fontVariables = `${inter.variable} ${fredoka.variable}`;
