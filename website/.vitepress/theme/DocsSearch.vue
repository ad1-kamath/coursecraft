<script setup lang="ts">
import type MiniSearch from 'minisearch'
import { useData, useRouter } from 'vitepress'
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue'

const { theme } = useData()
const router = useRouter()
const dialog = ref<HTMLDialogElement>()
const index = shallowRef<MiniSearch>()
const failed = ref(false)
const query = ref('')

interface Hit { id: string; title: string; under: string; before: string; match: string; after: string }

/** The index holds HTML entities as they are in the page. */
function plain(html: string): string {
  return new DOMParser().parseFromString(html, 'text/html').body.textContent ?? ''
}

/** A few words of the text around the first word found. */
function excerpt(text: string, terms: string[]) {
  const lower = text.toLowerCase()
  const [at, term] = terms
    .map((t): [number, string] => [lower.indexOf(t), t])
    .filter(([i]) => i >= 0)
    .sort((a, b) => a[0] - b[0])[0] ?? [0, '']
  const from = at > 50 ? text.indexOf(' ', at - 50) + 1 : 0
  const end = at + term.length
  return {
    before: (from ? '… ' : '') + text.slice(from, at),
    match: text.slice(at, end),
    after: text.slice(end, end + 90) + (text.length > end + 90 ? ' …' : ''),
  }
}

const hits = computed<Hit[]>(() => {
  if (!index.value || !query.value.trim()) return []
  return index.value.search(query.value).slice(0, 8).map((r) => ({
    id: r.id,
    title: plain(r.title),
    under: r.titles.map(plain).join(', '),
    ...excerpt(plain(r.text ?? '').replace(/\s+/g, ' ').trim(), r.terms),
  }))
})

/** The index is loaded the first time someone searches. */
async function load() {
  if (index.value) return
  failed.value = false
  try {
    const [{ default: Search }, { default: locales }] = await Promise.all([import('minisearch'), import('@localSearchIndex')])
    index.value = Search.loadJSON((await locales.root()).default, {
      ...theme.value.search.options.miniSearch.options,
      searchOptions: { fuzzy: 0.2, prefix: true, combineWith: 'AND', boost: { title: 4, titles: 2 } },
    })
  } catch {
    failed.value = true
  }
}
function open() {
  if (!dialog.value?.open) dialog.value?.showModal()
  load()
}
const close = () => dialog.value?.close()

function go(hit?: Hit) {
  if (!hit) return
  close()
  router.go(hit.id)
}

/** The arrows move through the field and the results. */
function move(step: number) {
  const stops = [...(dialog.value?.querySelectorAll<HTMLElement>('input, li a') ?? [])]
  stops[stops.indexOf(document.activeElement as HTMLElement) + step]?.focus()
}

function shortcut(e: KeyboardEvent) {
  const typing = (e.target as HTMLElement).closest?.('input, textarea, select, [contenteditable]')
  if ((e.key === 'k' && (e.ctrlKey || e.metaKey)) || (e.key === '/' && !typing)) {
    e.preventDefault()
    open()
  }
}
onMounted(() => document.addEventListener('keydown', shortcut))
onBeforeUnmount(() => document.removeEventListener('keydown', shortcut))
watch(() => router.route.path, close)
</script>

<template>
  <button class="docs-search" type="button" aria-keyshortcuts="/ Control+K" @click="open">
    <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM15.5 15.5 20 20" /></svg>
    Search the docs <kbd aria-hidden="true">/</kbd>
  </button>
  <dialog ref="dialog" class="search" aria-label="Search the docs" @click.self="close" @keydown.down.prevent="move(1)" @keydown.up.prevent="move(-1)">
    <form @submit.prevent="go(hits[0])">
      <input v-model="query" type="search" placeholder="Search the docs" aria-label="Search the docs" autocomplete="off" autofocus />
      <button type="button" @click="close">Close</button>
    </form>
    <p v-if="failed" role="alert">The search could not load. Check your connection and open it again.</p>
    <p v-else-if="index && query.trim() && !hits.length" role="status">Nothing found for “{{ query.trim() }}”. Try a shorter word.</p>
    <ul v-if="hits.length">
      <li v-for="hit in hits" :key="hit.id">
        <a :href="hit.id" @click.prevent="go(hit)">
          <strong>{{ hit.title }}</strong> <small v-if="hit.under">{{ hit.under }}</small>
          <span>{{ hit.before }}<mark>{{ hit.match }}</mark>{{ hit.after }}</span>
        </a>
      </li>
    </ul>
  </dialog>
</template>
