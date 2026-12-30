<script setup lang="ts">
import { DOCS } from '../docs'

defineProps<{ path: string }>()
</script>

<template>
  <nav class="docs-menu" aria-label="Documentation">
    <details v-for="group in DOCS" :key="group.title" :open="group.pages.some((p) => p.path === path)">
      <summary>{{ group.title }}</summary>
      <ul>
        <li v-for="p in group.pages" :key="p.path">
          <a :href="p.path" :aria-current="p.path === path ? 'page' : undefined">{{ p.title }}</a>
        </li>
      </ul>
    </details>
  </nav>
</template>
