<script setup lang="ts">
import { useData } from 'vitepress'
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { DOCS, findDoc } from '../docs'
import { REPO, splitPath } from '../site'
import DocsMenu from './DocsMenu.vue'
import DocsSearch from './DocsSearch.vue'

const { page } = useData()
const path = computed(() => `/${splitPath(page.value.relativePath)[1]}`)
const here = computed(() => findDoc(path.value))

const all = DOCS.flatMap((g) => g.pages)
const place = computed(() => all.indexOf(here.value.page))
const previous = computed(() => all[place.value - 1])
const next = computed(() => all[place.value + 1])

const headings = computed(() => page.value.headers)

/** The last heading that has scrolled past the top. */
const current = ref('')
function follow() {
  const passed = headings.value.filter((h) => (document.getElementById(h.slug)?.getBoundingClientRect().top ?? Infinity) < 140)
  current.value = passed.at(-1)?.slug ?? ''
}
onMounted(() => {
  follow()
  addEventListener('scroll', follow, { passive: true })
})
onBeforeUnmount(() => removeEventListener('scroll', follow))

/** The picture of the page that is open larger. */
const larger = ref<HTMLDialogElement>()
const picture = ref<{ src: string; alt: string; width: number }>()
function enlarge(e: MouseEvent) {
  const img = (e.target as HTMLElement).closest('.picture')?.querySelector('img')
  if (!img) return
  picture.value = { src: img.src, alt: img.alt, width: Number(img.getAttribute('width')) }
  larger.value?.showModal()
}

const menu = ref<HTMLDetailsElement>()
watch(path, () => {
  larger.value?.close()
  if (menu.value) menu.value.open = false
})
</script>

<template>
  <div class="docs wrap">
    <aside>
      <DocsSearch />
      <details ref="menu" class="docs-menu-small">
        <summary><span>{{ here.group }}</span> {{ here.page.title }}</summary>
        <DocsMenu :path="path" />
      </details>
      <DocsMenu class="docs-menu-wide" :path="path" />
    </aside>

    <article>
      <Content class="prose" @click="enlarge" />
      <footer>
        <nav aria-label="Previous and next page">
          <a v-if="previous" :href="previous.path" rel="prev"><span>Previous</span> {{ previous.title }}</a>
          <a v-if="next" :href="next.path" rel="next"><span>Next</span> {{ next.title }}</a>
        </nav>
        <a :href="`${REPO}/edit/main/website/${page.relativePath}`">Suggest a change to this page</a>
      </footer>
    </article>

    <nav v-if="headings.length > 1" class="on-page" aria-labelledby="on-page">
      <h2 id="on-page">On this page</h2>
      <ul>
        <li v-for="h in headings" :key="h.slug">
          <a :href="`#${h.slug}`" :aria-current="h.slug === current ? 'location' : undefined">{{ h.title }}</a>
        </li>
      </ul>
    </nav>

    <dialog ref="larger" class="larger" aria-label="Picture" @click="larger?.close()">
      <button type="button" autofocus>Close</button>
      <img v-if="picture" :src="picture.src" :alt="picture.alt" :width="picture.width" />
    </dialog>
  </div>
</template>
