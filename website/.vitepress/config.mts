import { defineConfig, type HeadConfig } from 'vitepress'
import { texts } from './content/all'
import { findDoc, isDocs } from './docs'
import { media } from './media'
import { latestOf, loadReleases } from './releases'
import { languageRedirect, LOCALES, REPO, SITE, splitPath, type LocaleKey } from './site'

const locales = Object.entries(LOCALES) as [LocaleKey, (typeof LOCALES)[LocaleKey]][]

export default defineConfig({
  title: 'CourseCraft',
  titleTemplate: false,
  cleanUrls: true,
  appearance: false,
  srcExclude: ['README.md'],
  markdown: {
    headers: { level: [2, 2] },
    theme: 'github-light',
    container: { tipLabel: 'Tip', warningLabel: 'Careful' },
    config: media,
  },
  themeConfig: {
    // The index of the documentation: DocsSearch.vue has the search itself.
    search: { provider: 'local', options: { miniSearch: { options: { fields: ['title', 'titles', 'text'], storeFields: ['title', 'titles', 'text'] } } } },
  },
  sitemap: { hostname: SITE },
  locales: Object.fromEntries(locales.map(([key, l]) => [key, { label: l.label, lang: l.lang }])),
  head: [
    ['link', { rel: 'icon', href: '/logo.svg', type: 'image/svg+xml' }],
    ['link', { rel: 'apple-touch-icon', href: '/apple-touch-icon.png' }],
    ['meta', { name: 'theme-color', content: '#ffffff' }],
    // Hides the opening scene before the first paint, only where it is going to play.
    ['script', {}, "matchMedia('(prefers-reduced-motion: reduce)').matches||document.documentElement.classList.add('motion')"],
  ],
  /** Each page carries the texts of its own language only. */
  transformPageData(pageData) {
    const { site, features } = texts[splitPath(pageData.relativePath)[0]]
    return { texts: site, features: pageData.frontmatter.layout === 'features' ? features : undefined } as object
  },
  async transformHead({ pageData, title, description }): Promise<HeadConfig[]> {
    if (pageData.isNotFound) return [['meta', { name: 'robots', content: 'noindex' }]]
    const [locale, path] = splitPath(pageData.relativePath)
    const docs = isDocs(pageData.relativePath)
    const url = SITE + LOCALES[locale].path + path
    const head: HeadConfig[] = [
      ['link', { rel: 'canonical', href: url }],
      ['meta', { property: 'og:type', content: docs ? 'article' : 'website' }],
      ['meta', { property: 'og:site_name', content: 'CourseCraft' }],
      ['meta', { property: 'og:locale', content: LOCALES[locale].lang }],
      ['meta', { property: 'og:url', content: url }],
      ['meta', { property: 'og:title', content: title }],
      ['meta', { property: 'og:description', content: description }],
      ['meta', { property: 'og:image', content: `${SITE}/og.jpg` }],
      ['meta', { property: 'og:image:width', content: '1200' }],
      ['meta', { property: 'og:image:height', content: '630' }],
      ['meta', { name: 'twitter:card', content: 'summary_large_image' }],
    ]
    if (docs) {
      const { page } = findDoc(`/${path}`)
      const trail = [{ name: 'Documentation', item: `${SITE}/docs/` }]
      if (path !== 'docs/') trail.push({ name: page.title, item: url })
      head.push(['script', { type: 'application/ld+json' }, JSON.stringify({
        '@context': 'https://schema.org',
        '@type': 'BreadcrumbList',
        itemListElement: trail.map((t, i) => ({ '@type': 'ListItem', position: i + 1, ...t })),
      })])
      return head
    }
    head.push(
      ...locales.map(([, l]): HeadConfig => ['link', { rel: 'alternate', hreflang: l.lang, href: SITE + l.path + path }]),
      ['link', { rel: 'alternate', hreflang: 'x-default', href: `${SITE}/${path}` }],
    )
    if (locale === 'root') head.unshift(['script', {}, languageRedirect(path)])
    if (['landing', 'features', 'download'].includes(pageData.frontmatter.layout)) {
      const latest = latestOf(await loadReleases())
      head.push(['script', { type: 'application/ld+json' }, JSON.stringify({
        '@context': 'https://schema.org',
        '@type': 'SoftwareApplication',
        name: 'CourseCraft',
        description,
        url,
        inLanguage: LOCALES[locale].lang,
        image: `${SITE}/og.jpg`,
        applicationCategory: 'EducationalApplication',
        operatingSystem: 'macOS, Windows, Linux',
        softwareVersion: latest.version,
        dateModified: latest.date,
        downloadUrl: `${SITE}${LOCALES[locale].path}download`,
        sameAs: REPO,
        license: 'https://opensource.org/license/mit',
        offers: { '@type': 'Offer', price: 0, priceCurrency: 'USD' },
      })])
    }
    return head
  },
})
