<script setup lang="ts">
import type { Person } from '../api/api'
import PersonAvatar from '../session/PersonAvatar.vue'
import { vTip } from '../ui/tooltip'
import { pressOnly } from '../ui/usePress'

const props = defineProps<{ person: Person }>()
const emit = defineEmits<{ press: [id: string] }>()

function onPress(event: MouseEvent) {
  if (event.currentTarget instanceof HTMLButtonElement) pressOnly(event.currentTarget)
  emit('press', props.person.id)
}
</script>

<template>
  <button v-tip="person.name" class="radar-person" type="button" @click="onPress">
    <PersonAvatar class="person-avatar" :name="person.name" :avatar="person.avatar" />
    <span class="person-name" dir="auto">{{ person.name }}</span>
  </button>
</template>

<style scoped>
.radar-person {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  justify-items: center;
  align-content: center;
  gap: 2px;
  width: var(--person-width, 96px);
  min-width: 44px;
  max-width: 96px;
  min-height: 44px;
  padding: 0;
  border: 0;
}
.radar-person > .person-avatar {
  width: 56px;
  height: 56px;
  border: 2px solid light-dark(var(--primary-ink), var(--primary));
  font-size: 18px;
}
.person-name { max-width: 100%; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; font-size: 12px; font-weight: 600; line-height: 14px; }
.radar-person:is(:hover, :focus-visible):not(:disabled) { background: color-mix(in srgb, var(--accent) 14%, transparent); }
.radar-person:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
.radar-person:active:not(:disabled) { background: color-mix(in srgb, var(--accent) 24%, transparent); }
</style>
