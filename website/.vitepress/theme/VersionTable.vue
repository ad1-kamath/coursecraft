<script setup lang="ts">
import { useData } from 'vitepress'
import { useContent } from '../content'
import type { File, Release, System } from '../releases'
import { fileLabel, formatDate, SYSTEMS } from './files'

defineProps<{ releases: Release[] }>()
const { lang } = useData()
const t = useContent()
const filesFor = (release: Release, system: System): File[] => release.files.filter((f) => f.system === system)
</script>

<template>
  <table class="versions">
    <thead>
      <tr>
        <th scope="col">{{ t.versions.all.version }}</th>
        <th v-for="s in SYSTEMS" :key="s.id" scope="col">{{ s.name }}</th>
      </tr>
    </thead>
    <tbody>
      <tr v-for="release in releases" :key="release.version">
        <th scope="row">
          <a :href="release.page" :title="t.versions.notes">{{ release.version }}</a>
          <span v-if="release.preview" class="preview">{{ t.versions.all.preview }}</span>
          <time :datetime="release.date">{{ formatDate(release.date, lang) }}</time>
        </th>
        <td v-for="s in SYSTEMS" :key="s.id" :data-system="s.name">
          <a v-for="file in filesFor(release, s.id)" :key="file.name" :href="file.url"
            :aria-label="`CourseCraft ${release.version}, ${s.name}, ${fileLabel(file, t)}`">{{ fileLabel(file, t) }}</a>
        </td>
      </tr>
    </tbody>
  </table>
</template>
