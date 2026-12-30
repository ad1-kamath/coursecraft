<script setup lang="ts">
import { useContent } from '../content'
import { REPO } from '../site'
import { data as version } from '../latest.data'
import player900 from './images/player-quiz-900.webp'
import player1600 from './images/player-quiz-1600.webp'
import InsideSlide from './InsideSlide.vue'
import Shot from './Shot.vue'
import Tour from './Tour.vue'
import TriggerDemo from './TriggerDemo.vue'

const t = useContent()
</script>

<template>
  <section class="hero wrap">
    <h1>{{ t.hero.title }}</h1>
    <div class="pitch">
      <p>{{ t.hero.text }}</p>
      <div class="actions">
        <a class="button" href="./download">{{ t.hero.download }}</a>
        <a class="link" :href="REPO">{{ t.hero.source }}</a>
      </div>
    </div>
    <TriggerDemo />
  </section>

  <InsideSlide />

  <Tour />

  <section class="learner">
    <div class="wrap">
      <Shot :small="player900" :large="player1600" :alt="t.learner.alt" :height="900" />
      <div>
        <h2>{{ t.learner.title }}</h2>
        <p>{{ t.learner.text }}</p>
        <ul><li v-for="point in t.learner.points" :key="point">{{ point }}</li></ul>
      </div>
    </div>
  </section>

  <section id="publish" class="publish">
    <div class="wrap">
      <h2>{{ t.publish.title }}</h2>
      <p>{{ t.publish.text }}</p>
      <dl>
        <div v-for="format in t.publish.formats" :key="format.name">
          <dt>{{ format.name }}</dt>
          <dd>{{ format.text }}</dd>
        </div>
      </dl>
    </div>
  </section>

  <section class="different">
    <div class="wrap">
      <h2>{{ t.different.title }}</h2>
      <div class="reasons">
        <div v-for="item in t.different.items" :key="item.title">
          <h3>{{ item.title }}</h3>
          <p>{{ item.text }}</p>
        </div>
        <a class="link" href="./features">{{ t.different.compare }}</a>
      </div>
    </div>
  </section>

  <section id="questions" class="questions">
    <div class="wrap">
      <h2>{{ t.faq.title }}</h2>
      <div>
        <details v-for="(item, i) in t.faq.items" :key="item.q" :open="i === 0">
          <summary>{{ item.q }}</summary>
          <p>{{ item.a }}</p>
        </details>
      </div>
    </div>
  </section>

  <section id="download" class="download">
    <div class="wrap">
      <div>
        <h2>{{ t.download.title }}</h2>
        <p>{{ t.download.text }}</p>
        <a class="button" href="./download">{{ t.download.button }} {{ version }}</a>
      </div>
      <dl>
        <div v-for="system in t.download.systems" :key="system.name">
          <dt>{{ system.name }}</dt>
          <dd>{{ system.text }}</dd>
        </div>
      </dl>
    </div>
  </section>
</template>
