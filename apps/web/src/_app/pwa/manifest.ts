import type { MetadataRoute } from 'next';

import messages from '../../../messages/fr.json';

const CREAM = '#FBF6EE';

/** The web app manifest (/manifest.webmanifest): installable, in French by default. */
export function manifest(): MetadataRoute.Manifest {
  return {
    name: 'PortFriendLio',
    short_name: 'PortFriendLio',
    description: messages.Metadata.description,
    lang: 'fr',
    dir: 'ltr',
    id: '/',
    start_url: '/',
    scope: '/',
    display: 'standalone',
    background_color: CREAM,
    theme_color: CREAM,
    icons: [
      { src: '/icons/icon-192.png', sizes: '192x192', type: 'image/png', purpose: 'any' },
      { src: '/icons/icon-512.png', sizes: '512x512', type: 'image/png', purpose: 'any' },
      {
        src: '/icons/icon-maskable-512.png',
        sizes: '512x512',
        type: 'image/png',
        purpose: 'maskable',
      },
    ],
  };
}
