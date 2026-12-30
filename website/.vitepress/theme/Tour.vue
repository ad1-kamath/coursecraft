<script setup lang="ts">
import { ref } from 'vue'
import { useContent } from '../content'
import design900 from './images/design-light-900.webp'
import design1600 from './images/design-light-1600.webp'
import editor900 from './images/editor-900.webp'
import editor1600 from './images/editor-1600.webp'
import publish900 from './images/publish-900.webp'
import publish1600 from './images/publish-1600.webp'
import quiz900 from './images/quiz-editor-900.webp'
import quiz1600 from './images/quiz-editor-1600.webp'
import trigger900 from './images/trigger-dialog-900.webp'
import trigger1600 from './images/trigger-dialog-1600.webp'
import Shot from './Shot.vue'

const t = useContent()
const active = ref(0)
const shots = [
  [editor900, editor1600],
  [design900, design1600],
  [trigger900, trigger1600],
  [quiz900, quiz1600],
  [publish900, publish1600],
]
</script>

<template>
  <section id="how" class="tour">
    <div class="wrap">
      <h2>{{ t.tour.title }}</h2>
      <ol>
        <li v-for="(step, i) in t.tour.steps" :key="i" :class="{ active: i === active }">
          <h3><button type="button" :aria-expanded="i === active" @click="active = i">
            <span class="number">{{ i + 1 }}</span>{{ step.title }}
          </button></h3>
          <p>{{ step.text }}</p>
          <Shot :small="shots[i][0]" :large="shots[i][1]" :alt="step.alt" />
        </li>
      </ol>
    </div>
  </section>
</template>
