export const SITE = 'https://getcoursecraft.org'
export const REPO = 'https://github.com/ad1-kamath/coursecraft'

/** Every language of the site. The key is the VitePress locale; `root` is served at `/`. */
export const LOCALES = {
  root: { lang: 'en', label: 'English', path: '/' },
  es: { lang: 'es', label: 'Español', path: '/es/' },
  fr: { lang: 'fr', label: 'Français', path: '/fr/' },
  de: { lang: 'de', label: 'Deutsch', path: '/de/' },
  it: { lang: 'it', label: 'Italiano', path: '/it/' },
  pt: { lang: 'pt-BR', label: 'Português (Brasil)', path: '/pt/' },
  ru: { lang: 'ru', label: 'Русский', path: '/ru/' },
  zh: { lang: 'zh-Hans', label: '简体中文', path: '/zh/' },
  ja: { lang: 'ja', label: '日本語', path: '/ja/' },
  ko: { lang: 'ko', label: '한국어', path: '/ko/' },
} as const

export type LocaleKey = keyof typeof LOCALES

/** Where the browser keeps the language chosen in the menu. */
export const CHOICE = 'language'

/**
 * A script for the head of the English pages. It opens the same page in the language chosen
 * in the menu or, before any choice, in the first of the browser's languages that the site has.
 * The other pages have their language in the address, so they always stay as they are.
 */
export function languageRedirect(path: string): string {
  const others = Object.fromEntries(Object.entries(LOCALES).filter(([key]) => key !== 'root').map(([key, l]) => [key, l.path]))
  return `(function(){var o=${JSON.stringify(others)},k;try{k=localStorage.getItem('${CHOICE}')}catch(e){}`
    + `if(!k)k=(navigator.languages||[navigator.language]).map(function(l){return l.toLowerCase().split('-')[0]}).find(function(l){return l==='en'||o[l]});`
    + `if(o[k])location.replace(o[k]+${JSON.stringify(path)}+location.search+location.hash)})()`
}

/** `it/download.md` becomes `['it', 'download']`: the language and the page below it. */
export function splitPath(relativePath: string): [LocaleKey, string] {
  const path = relativePath.replace(/(^|\/)index\.md$/, '$1').replace(/\.md$/, '')
  const found = (Object.keys(LOCALES) as LocaleKey[]).find((key) => key !== 'root' && path.startsWith(`${key}/`))
  return found ? [found, path.slice(found.length + 1)] : ['root', path]
}
