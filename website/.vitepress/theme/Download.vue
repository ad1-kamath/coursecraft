<script setup lang="ts">
import { useData } from 'vitepress'
import { computed, onMounted, ref } from 'vue'
import { useContent } from '../content'
import { latestOf, type System } from '../releases'
import { data as releases } from '../releases.data'
import { fileLabel, formatDate, formatSize, SYSTEMS } from './files'
import VersionTable from './VersionTable.vue'

const RECENT = 8
const { lang } = useData()
const t = useContent()
const latest = latestOf(releases)
const earlier = releases.filter((r) => r !== latest)

const systems = SYSTEMS.map((s) => {
  const [main, ...others] = latest.files.filter((f) => f.system === s.id)
  return { ...s, main, others }
})

const released = computed(() =>
  t.value.versions.released.replace('{version}', latest.version).replace('{date}', formatDate(latest.date, lang.value)),
)

const yours = ref<System>()
onMounted(() => {
  const agent = navigator.userAgent
  if (/Android|iPhone|iPad/.test(agent) || (/Macintosh/.test(agent) && navigator.maxTouchPoints > 1)) return
  yours.value = /Windows/.test(agent) ? 'windows' : /Macintosh/.test(agent) ? 'macos' : /Linux/.test(agent) ? 'linux' : undefined
})
</script>

<template>
  <div class="wrap downloads">
    <h1>{{ t.versions.title }}</h1>
    <p class="released">
      {{ released }}
      <a :href="latest.page">{{ t.versions.notes }}</a>
      <a v-if="latest.checksums" :href="latest.checksums">{{ t.versions.checksums }}</a>
    </p>

    <div class="systems">
      <section v-for="s in systems" :key="s.id" :class="{ yours: s.id === yours }">
        <h2>{{ s.name }}</h2>
        <p class="hint">{{ s.id === yours ? t.versions.yours : '' }}</p>
        <template v-if="s.main">
          <a class="button" :href="s.main.url">{{ t.versions.get }} <span>{{ fileLabel(s.main, t) }}, {{ formatSize(s.main.size, lang) }}</span></a>
          <ul :aria-label="t.versions.otherFiles">
            <li v-for="file in s.others" :key="file.name">
              <a :href="file.url">{{ fileLabel(file, t) }}</a> <span>{{ formatSize(file.size, lang) }}</span>
            </li>
          </ul>
        </template>
        <h3>{{ t.versions.first.title }}</h3>
        <p v-for="line in t.versions.first[s.id]" :key="line">{{ line }}</p>
      </section>
    </div>

    <section id="versions" class="every">
      <h2>{{ t.versions.all.title }}</h2>
      <p>{{ t.versions.all.text }}</p>
      <VersionTable :releases="earlier.slice(0, RECENT)" />
      <details v-if="earlier.length > RECENT">
        <summary>{{ t.versions.all.more.replace('{count}', String(earlier.length - RECENT)) }}</summary>
        <VersionTable :releases="earlier.slice(RECENT)" />
      </details>
    </section>
  </div>
</template>
