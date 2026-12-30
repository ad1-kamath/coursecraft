<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { useContent } from '../content'
import move from './images/move.webp'

const t = useContent()
const section = ref<HTMLElement>()
const stack = ref<HTMLElement>()
const active = ref(0)
let frame = 0

const ease = (x: number) => x * x * (3 - 2 * x)
const clamp = (x: number) => Math.min(1, Math.max(0, x))

/** Scrolling opens the slide, walks through its parts, then closes it again. */
function update() {
  frame = 0
  if (!section.value || !stack.value) return
  const box = section.value.getBoundingClientRect()
  const p = clamp(-box.top / (box.height - innerHeight))
  const open = ease(clamp(p / 0.2)) * (1 - ease(clamp((p - 0.86) / 0.14)))
  stack.value.style.setProperty('--open', open.toFixed(4))
  active.value = Math.min(3, Math.floor(clamp((p - 0.12) / 0.74) * 4))
}
function onScroll() {
  frame ||= requestAnimationFrame(update)
}

onMounted(() => {
  if (matchMedia('(prefers-reduced-motion: reduce)').matches) return
  addEventListener('scroll', onScroll, { passive: true })
  addEventListener('resize', onScroll)
  update()
})
onBeforeUnmount(() => {
  removeEventListener('scroll', onScroll)
  removeEventListener('resize', onScroll)
  cancelAnimationFrame(frame)
})
</script>

<template>
  <section ref="section" class="inside">
    <div class="pinned">
      <div class="wrap">
        <div class="parts">
          <h2>{{ t.inside.title }}</h2>
          <ol>
            <li v-for="(part, i) in t.inside.parts" :key="i" :class="{ active: i === active }">
              <h3>{{ part.name }}</h3>
              <p>{{ part.text }}</p>
            </li>
          </ol>
        </div>
        <div class="scene" aria-hidden="true">
          <div ref="stack" class="stack">
            <div class="plane base" :class="{ active: active === 0 }"><img :src="move" alt="" width="1376" height="768" /></div>
            <div class="plane objects" :class="{ active: active === 1 }">
              <strong>{{ t.inside.slide.title }}</strong><span>{{ t.inside.slide.button }}</span>
            </div>
            <div class="plane popup" :class="{ active: active === 2 }">
              <div><strong>{{ t.inside.slide.layer }}</strong><p>{{ t.inside.slide.layerText }}</p></div>
            </div>
            <div class="plane controls" :class="{ active: active === 3 }">
              <div><svg viewBox="0 0 24 24"><path d="M7 4.5v15l12-7.5z" /></svg><i></i><span>0:08 / 0:16</span></div>
            </div>
          </div>
        </div>
      </div>
    </div>
  </section>
</template>
