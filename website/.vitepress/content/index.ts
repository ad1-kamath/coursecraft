import { useData } from 'vitepress'
import { computed } from 'vue'
import { en, type Content } from './en'
import type { Features } from './features/en'

/** What `transformPageData` in `config.mts` adds to every page, in the page's language. */
interface Texts { texts?: Content; features?: Features }

/** The texts of the page's language. Only the 404 page has none of its own: it is in English. */
export function useContent() {
  const { page } = useData()
  return computed(() => (page.value as Texts).texts ?? en)
}

/** The texts of the features page. */
export function useFeatures() {
  const { page } = useData()
  return computed(() => (page.value as Texts).features!)
}
