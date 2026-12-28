import seal from './Seal.svg?raw';
import { logoArt, logoKeys } from './LogoArt';
import catalog from './Logos.json';
import type { Logo } from './Preferences.svelte';

const sources = new Map<Logo,string>();
export const logoChoices = logoKeys.map(key => ({
  key, name:catalog[key].label,
  get src() {return logoSrc(key);},
}));

export function logoSrc(key:Logo) {
  if (!Object.hasOwn(catalog,key)) key='classic';
  let src=sources.get(key);
  if (!src) {
    src='data:image/svg+xml,' + encodeURIComponent(logoArt(seal,key));
    sources.set(key,src);
  }
  return src;
}
