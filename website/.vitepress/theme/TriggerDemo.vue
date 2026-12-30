<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import { useContent } from '../content'
import breathe from './images/breathe.webp'
import connect from './images/connect.webp'
import move from './images/move.webp'
import breatheCard from './images/breathe-card.webp'
import connectCard from './images/connect-card.webp'
import moveCard from './images/move-card.webp'

type Card = 'move' | 'breathe' | 'connect'
const t = useContent()
const cards: Card[] = ['move', 'breathe', 'connect']
const scenes = { move, breathe, connect }
const pictures = { move: moveCard, breathe: breatheCard, connect: connectCard }

const trigger = reactive({ action: 'layer', event: 'click', object: 'move' as Card })
const shown = ref<'layer' | 'jump' | null>(null)
const visited = ref<Card | null>(null)
const message = ref<'hint' | 'ran' | 'nothing'>('hint')
const slide = ref<HTMLElement>()

function reset() {
  shown.value = null
  visited.value = null
  message.value = 'hint'
}
watch(trigger, reset)

async function run(viaKeyboard: boolean) {
  message.value = 'ran'
  if (trigger.action === 'state') {
    visited.value = trigger.object
    return
  }
  shown.value = trigger.action as 'layer' | 'jump'
  if (viaKeyboard) {
    await nextTick()
    slide.value?.querySelector<HTMLElement>('.leave')?.focus()
  }
}

function click(card: Card, e: MouseEvent) {
  const viaKeyboard = e.detail === 0
  if (card !== trigger.object) message.value = 'nothing'
  // The keyboard has no hover, so Enter runs a hover trigger too.
  else if (trigger.event === 'click' || viaKeyboard) run(viaKeyboard)
}

function hover(card: Card) {
  if (trigger.event === 'hover' && card === trigger.object) run(false)
}

/* The opening scene: the slide is built, the trigger is written, a cursor tries it. Then the
   visitor takes over. Touching the demo at any point ends the scene. */
const DONE = 9
const step = ref(0)
let timers: number[] = []

function finish() {
  if (step.value === DONE) return
  timers.forEach(clearTimeout)
  step.value = DONE
  shown.value = null
}

onMounted(() => {
  if (matchMedia('(prefers-reduced-motion: reduce)').matches) return finish()
  const at = (ms: number, what: () => void) => timers.push(window.setTimeout(what, ms))
  const starts = [200, 1300, 1800, 2250, 2700, 3700]
  starts.forEach((ms, i) => at(ms, () => (step.value = i + 1)))
  at(3850, () => (shown.value = 'layer'))
  at(6300, finish)
})
onBeforeUnmount(() => timers.forEach(clearTimeout))

async function leave() {
  shown.value = null
  message.value = 'hint'
  await nextTick()
  slide.value?.querySelector<HTMLElement>('.card.target')?.focus({ preventScroll: true })
}
</script>

<template>
  <div class="demo" role="group" :aria-label="t.demo.label" :data-step="step"
    @pointerdown="finish" @keydown="finish" @focusin="finish">
    <div class="sentence">
      <p>
        <template v-for="part in t.demo.order" :key="part">
          <select v-if="part === 'action'" v-model="trigger.action" class="word w1" :aria-label="t.demo.actionLabel">
            <option v-for="(name, key) in t.demo.actions" :key="key" :value="key">{{ name }}</option>
          </select>
          <span v-else-if="part === 'joiner'" class="word w2">{{ t.demo.joiner }}</span>
          <select v-else-if="part === 'event'" v-model="trigger.event" class="word w2" :aria-label="t.demo.eventLabel">
            <option v-for="(name, key) in t.demo.events" :key="key" :value="key">{{ name }}</option>
          </select>
          <select v-else v-model="trigger.object" class="word w3" :aria-label="t.demo.objectLabel">
            <option v-for="card in cards" :key="card" :value="card">{{ t.demo.cards[card].object }}</option>
          </select>
          {{ ' ' }}
        </template>
      </p>
    </div>
    <div ref="slide" class="slide">
      <template v-if="shown !== 'jump'">
        <div class="stage" :inert="shown === 'layer'">
          <p class="slide-title">{{ t.demo.slideTitle }}</p>
          <div class="cards">
            <button v-for="card in cards" :key="card" type="button" class="card"
              :class="{ target: card === trigger.object, visited: card === visited }"
              @click="click(card, $event)" @pointerenter="hover(card)">
              <img :src="pictures[card]" alt="" width="720" height="720" />
              <strong>{{ t.demo.cards[card].name }}</strong>
              <span>{{ t.demo.cards[card].text }}</span>
              <svg v-if="card === visited" class="tick" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12.5l4.5 4.5L19 7.5" /></svg>
              <i v-if="card === trigger.object" class="handles" aria-hidden="true"><b v-for="n in 8" :key="n" /></i>
            </button>
          </div>
        </div>
        <div v-if="shown === 'layer'" class="layer" @keydown.esc="leave">
          <div>
            <strong>{{ t.demo.cards[trigger.object].name }}</strong>
            <p>{{ t.demo.cards[trigger.object].more }}</p>
            <button type="button" class="leave" @click="leave">{{ t.demo.close }}</button>
          </div>
        </div>
      </template>
      <div v-else class="lesson">
        <img :src="scenes[trigger.object]" alt="" width="1376" height="768" />
        <div>
          <strong>{{ t.demo.lesson }} {{ t.demo.cards[trigger.object].name }}</strong>
          <button type="button" class="leave" @click="leave">{{ t.demo.back }}</button>
        </div>
      </div>
      <svg v-if="step < DONE" class="cursor" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 2.5v17l4.6-4.3 2.9 6.6 3-1.3-2.9-6.5 6.4-.4z" /></svg>
    </div>
    <div class="status">
      <span role="status">{{ step === DONE ? t.demo[message] : '' }}</span>
      <button v-if="visited" type="button" @click="reset">{{ t.demo.reset }}</button>
    </div>
  </div>
</template>
