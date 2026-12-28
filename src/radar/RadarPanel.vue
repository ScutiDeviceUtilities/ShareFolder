<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue'
import type { Person } from '../api/api'
import RadarPerson from './RadarPerson.vue'
import { placeFor, type Place } from './radar-place'

const props = defineProps<{ people: Person[]; label: string; empty: string }>()
const emit = defineEmits<{ press: [id: string] }>()

type Placement = { place?: Place; arrivalName: string }
const placements = new Map<string, Placement>()
const entries = shallowRef<(Placement & { person: Person })[]>([])

watch(() => new Map(props.people.map((person) => [person.id, person] as const)), (current) => {
  const taken: Place[] = []
  for (const [id, spot] of placements) {
    if (!current.has(id)) placements.delete(id)
    else if (spot.place) taken.push(spot.place)
  }
  for (const [id, person] of current) {
    if (!placements.has(id)) placements.set(id, { arrivalName: person.name })
  }
  const next: typeof entries.value = []
  for (const [id, spot] of placements) {
    const person = current.get(id)
    if (!person) continue
    if (!spot.place) {
      spot.place = placeFor(id, taken)
      if (spot.place) taken.push(spot.place)
    }
    next.push({ person, ...spot })
  }
  entries.value = next
}, { immediate: true })

function slotStyle(place?: Place) {
  if (place) return { left: `${50 + place.x * 50}%`, top: `${50 + place.y * 50}cqw` }
}

const panel = ref<HTMLElement>()
const freeHeight = ref<string>()
const liveReady = ref(false)
let liveTimer: ReturnType<typeof setTimeout> | undefined
let observer: ResizeObserver | undefined
let view: HTMLElement | null = null

function fitHeight() {
  if (!panel.value || !view) return
  const top = panel.value.getBoundingClientRect().top - view.getBoundingClientRect().top + view.scrollTop - view.clientTop
  freeHeight.value = `${Math.max(0, Math.floor(view.clientHeight - top))}px`
}

watch(entries, fitHeight, { flush: 'post' })
onMounted(() => {
  liveTimer = setTimeout(() => { liveReady.value = true }, 50)
  view = panel.value?.closest<HTMLElement>('.shell-view') ?? null
  if (!view) return
  fitHeight()
  if (typeof ResizeObserver === 'undefined') return
  observer = new ResizeObserver(fitHeight)
  observer.observe(view)
  for (let part: Element | null | undefined = panel.value; part && part !== view; part = part.parentElement) {
    for (let sibling = part.previousElementSibling; sibling; sibling = sibling.previousElementSibling) observer.observe(sibling)
  }
})
onBeforeUnmount(() => {
  clearTimeout(liveTimer)
  observer?.disconnect()
})
</script>

<template>
  <section ref="panel" class="radar-panel" :aria-label="label">
    <div class="radar" :style="{ '--free-height': freeHeight }">
      <div class="face">
        <div class="dial" aria-hidden="true">
          <div class="sweep" />
          <div class="inner-ring" />
        </div>
        <div v-if="!entries.length" class="empty">
          <p>{{ empty }}</p>
          <slot />
        </div>
      </div>
      <ul v-if="entries.length" class="people" role="list">
        <li v-for="{ person, place } in entries" :key="person.id" class="radar-entry" :class="{ placed: place }" :style="slotStyle(place)">
          <RadarPerson :person="person" @press="emit('press', $event)" />
        </li>
      </ul>
    </div>
    <div class="sr-only" aria-live="polite" aria-relevant="additions">
      <template v-if="liveReady">
        <div v-for="entry in entries" :key="entry.person.id">{{ entry.arrivalName }} appeared</div>
      </template>
    </div>
  </section>
</template>

<style scoped>
.radar-panel { position: relative; min-width: 0; }
.radar {
  /* Scroll rather than crowd the buttons on short pages. */
  --radar-height: max(328px, calc(var(--free-height, var(--view-height)) - var(--page)));
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  width: min(100%, 560px, var(--radar-height));
  margin-inline: auto;
  container-type: inline-size;
}
.face { grid-area: 1 / 1; align-self: start; position: relative; width: 100%; aspect-ratio: 1; }
.dial {
  --radar-line: color-mix(in srgb, var(--accent) 28%, transparent);
  position: absolute;
  inset: 0;
  overflow: hidden;
  border: 1px solid var(--radar-line);
  border-radius: 50%;
  background: color-mix(in srgb, var(--accent) 10%, var(--panel));
  pointer-events: none;
}
.dial::before, .dial::after { content: ''; position: absolute; background: var(--radar-line); }
.dial::before { inset: 50% 0 auto; height: 1px; }
.dial::after { inset: 0 auto 0 50%; width: 1px; }
.inner-ring { position: absolute; inset: 25%; border: 1px solid var(--radar-line); border-radius: 50%; }
.sweep {
  position: absolute;
  inset: 0;
  border-radius: 50%;
  background: conic-gradient(from -60deg, transparent, color-mix(in srgb, var(--accent) 26%, transparent) 60deg, transparent 60deg);
  animation: radar-sweep 4s linear infinite;
}
@keyframes radar-sweep { to { transform: rotate(1turn); } }
.empty {
  position: absolute;
  inset: 0;
  display: grid;
  align-content: center;
  justify-items: center;
  gap: 6px;
  padding-inline: 15%;
  text-align: center;
  color: var(--muted);
}
.empty p { color: var(--text); font-size: 15px; font-weight: 650; }
.people {
  grid-area: 1 / 1;
  position: relative;
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 8px;
  margin: 0;
  padding: 0;
  list-style: none;
}
.people:has(> .radar-entry:not(.placed)) { padding-block-start: calc(100% + var(--gap)); }
.radar-entry { animation: radar-arrival .2s ease-out; }
.placed { position: absolute; translate: -50% -50%; --person-width: min(96px, 21cqw); }
.radar-entry:focus-within { z-index: 1; }
@keyframes radar-arrival {
  from { opacity: 0; transform: translateY(4px) scale(.97); }
  to { opacity: 1; transform: none; }
}
</style>
