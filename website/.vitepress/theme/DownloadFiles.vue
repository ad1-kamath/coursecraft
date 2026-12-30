<script setup lang="ts">
import { useData } from 'vitepress'
import { useContent } from '../content'
import { data as latest } from '../files.data'
import type { System } from '../releases'
import { fileLabel, formatSize } from './files'

const props = defineProps<{ system: System }>()
const { lang } = useData()
const t = useContent()
const files = latest.files.filter((f) => f.system === props.system)
</script>

<template>
  <div class="files">
    <p>Version {{ latest.version }}</p>
    <ul>
      <li v-for="file in files" :key="file.name">
        <a :href="file.url">{{ fileLabel(file, t) }}</a> <span>{{ formatSize(file.size, lang) }}</span>
      </li>
    </ul>
  </div>
</template>
