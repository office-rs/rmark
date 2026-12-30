// Font channel for the reference host (appendix C-1, channel 2): the
// vite plugin emits/serves the npm asset packages' merged manifest —
// the Pages demo never touches a CDN. Slice urls resolve relative to
// the manifest, so the --base=/rmark/ subpath is inherited.

import { manifestUrl } from 'virtual:rword-fonts';

export const FONT_SLICES = {
  manifests: [manifestUrl],
  // The plugin manifest already carries BOTH default families
  // (notosans + notosanscjksc) — the CDN default channel would
  // family-key-conflict on merge.
  includeDefaultNoto: false,
};
