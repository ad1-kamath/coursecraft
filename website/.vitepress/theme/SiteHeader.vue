<script setup lang="ts">
import { useData } from 'vitepress'
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useContent } from '../content'
import { isDocs } from '../docs'
import { CHOICE, LOCALES, REPO, splitPath, type LocaleKey } from '../site'

const { localeIndex, page } = useData()
const t = useContent()
const current = computed(() => LOCALES[localeIndex.value as LocaleKey])
const docs = computed(() => isDocs(page.value.relativePath))
/** The documentation is in English only. Leaving it loads the page anew, so that it opens in the visitor's language. */
const target = computed(() => (docs.value ? '_self' : undefined))
/** The same page in the other languages. */
const path = computed(() => (page.value.isNotFound ? '' : splitPath(page.value.relativePath)[1]))

const languages = ref<HTMLDetailsElement>()
function close() {
  if (languages.value) languages.value.open = false
}
function closeOutside(e: Event) {
  if (!languages.value?.contains(e.target as Node)) close()
}
/** The keyboard has moved on to something else. */
function leave(e: FocusEvent) {
  if (e.relatedTarget && !languages.value?.contains(e.relatedTarget as Node)) close()
}
function escape() {
  close()
  languages.value?.querySelector('summary')?.focus()
}
/** The next visit opens in this language. */
function choose(key: string) {
  try {
    localStorage.setItem(CHOICE, key)
  } catch {
    // Storage can be off: the visit goes on without it.
  }
}
watch(() => page.value.relativePath, close)
onMounted(() => document.addEventListener('pointerdown', closeOutside))
onBeforeUnmount(() => document.removeEventListener('pointerdown', closeOutside))
</script>

<template>
  <header class="site-header">
    <div class="wrap">
      <a class="brand" :href="current.path" :target="target"><img src="/logo.svg" alt="" width="36" height="36" />CourseCraft</a>
      <nav>
        <a :href="`${current.path}features`" :target="target">{{ t.nav.features }}</a>
        <a href="/docs/" hreflang="en" :aria-current="docs ? 'true' : undefined">{{ t.nav.docs }}</a>
        <a :href="`${current.path}download`" :target="target">{{ t.nav.download }}</a>
        <a :href="REPO">{{ t.nav.source }}</a>
      </nav>
      <details v-if="!docs" ref="languages" class="languages" @keydown.esc="escape" @focusout="leave">
        <summary :aria-label="`${t.nav.language}: ${current.label}`">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM3 12h18M12 3c5 5.5 5 12.5 0 18M12 3c-5 5.5-5 12.5 0 18" /></svg>
          {{ current.label }}
          <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M2 4l4 4 4-4" /></svg>
        </summary>
        <ul>
          <li v-for="(l, key) in LOCALES" :key="key">
            <a :href="l.path + path" :hreflang="l.lang" :lang="l.lang" :aria-current="key === localeIndex ? 'true' : undefined" @click="choose(key)">{{ l.label }}</a>
          </li>
        </ul>
      </details>
    </div>
  </header>
</template>
