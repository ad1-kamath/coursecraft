<script setup lang="ts">
import { useData } from 'vitepress'
import { computed } from 'vue'
import { useContent, useFeatures } from '../content'
import { LOCALES, type LocaleKey } from '../site'
import Compare from './Compare.vue'
import Media from './Media.vue'

const { localeIndex } = useData()
const t = useContent()
const f = useFeatures()
const home = computed(() => LOCALES[localeIndex.value as LocaleKey].path)
</script>

<template>
  <div class="features">
    <div class="wrap opening">
      <h1>{{ f.title }}</h1>
      <p>{{ f.text }}</p>
      <nav :aria-label="f.contents">
        <a v-for="c in f.chapters" :key="c.id" :href="`#${c.id}`">{{ c.name }}</a>
        <a href="#compare">{{ f.compare.name }}</a>
      </nav>
    </div>

    <section v-for="c in f.chapters" :id="c.id" :key="c.id" class="chapter" :class="{ pair: c.media.length > 1 }">
      <div class="wrap">
        <header>
          <h2>{{ c.title }}</h2>
          <p>{{ c.text }}</p>
        </header>
        <figure v-for="m in c.media" :key="m.name">
          <Media :name="m.name" :alt="m.alt" />
          <figcaption>{{ m.caption }}</figcaption>
        </figure>
        <dl>
          <div v-for="i in c.items" :key="i.name">
            <dt>{{ i.name }}</dt>
            <dd>{{ i.text }}</dd>
          </div>
        </dl>
      </div>
    </section>

    <Compare />

    <section class="download">
      <div class="wrap">
        <div>
          <h2>{{ t.download.title }}</h2>
          <p>{{ t.download.text }}</p>
          <a class="button" :href="`${home}download`">{{ t.hero.download }}</a>
        </div>
      </div>
    </section>
  </div>
</template>
