<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useFeatures } from '../content'

const props = defineProps<{ name: string; alt: string }>()
const f = useFeatures()

const images = import.meta.glob<string>('./images/features/*.webp', { eager: true, import: 'default', query: '?url' })
const videos = import.meta.glob<string>('./images/features/*.mp4', { eager: true, import: 'default', query: '?url' })
const small = images[`./images/features/${props.name}-900.webp`]
const large = images[`./images/features/${props.name}-1800.webp`]
const film = videos[`./images/features/${props.name}.mp4`]

const video = ref<HTMLVideoElement>()
const playing = ref(false)
/** Set when the visitor pauses, so scrolling back does not start the film again. */
let stopped = false

function toggle() {
  stopped = playing.value
  if (playing.value) video.value?.pause()
  else video.value?.play()
}

onMounted(() => {
  if (!video.value || matchMedia('(prefers-reduced-motion: reduce)').matches) return
  new IntersectionObserver(([entry]) => {
    if (!entry.isIntersecting) video.value?.pause()
    else if (!stopped) video.value?.play().catch(() => {})
  }, { threshold: 0.4 }).observe(video.value)
})
</script>

<template>
  <div v-if="film" class="film">
    <video ref="video" class="shot" :src="film" :poster="large" :aria-label="alt" width="1800" height="1092" muted loop
      playsinline preload="none" @play="playing = true" @pause="playing = false" />
    <button type="button" :aria-label="playing ? f.pause : f.play" @click="toggle">
      <svg viewBox="0 0 24 24" aria-hidden="true"><path :d="playing ? 'M7 5h3.5v14H7zM13.5 5H17v14h-3.5z' : 'M8 5l11 7-11 7z'" /></svg>
    </button>
  </div>
  <img v-else class="shot" :src="large" :srcset="`${small} 900w, ${large} 1800w`" sizes="(min-width: 80rem) 1216px, 94vw"
    :alt="alt" width="1800" height="1092" loading="lazy" decoding="async" />
</template>
