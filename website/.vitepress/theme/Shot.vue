<script setup lang="ts">
defineProps<{ small: string; large: string; alt: string; height?: number }>()
</script>

<template>
  <img class="shot" :src="large" :srcset="`${small} 900w, ${large} 1600w`" sizes="(min-width: 960px) 760px, 94vw"
    :alt="alt" width="1600" :height="height ?? 1000" loading="lazy" decoding="async" />
</template>
