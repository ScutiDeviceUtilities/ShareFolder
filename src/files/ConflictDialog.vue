<script setup lang="ts">
import { computed, ref, useId, watch } from 'vue'
import type { Conflict } from '../api/api'
import AppDialog from '../ui/AppDialog.vue'
import SelectMenu from '../ui/SelectMenu.vue'
import { press } from '../ui/usePress'

const props = defineProps<{ open: boolean; names: string[] }>()
const emit = defineEmits<{ 'update:open': [open: boolean]; choose: [choices: Record<string, Conflict>] }>()

const titleId = useId()
const button = ref<HTMLButtonElement>()
const choices = ref(new Map<string, Conflict>())
const options: { label: string; value: Conflict }[] = [
  { label: 'Keep both', value: 'KeepBoth' },
  { label: 'Replace', value: 'Replace' },
  { label: 'Skip', value: 'Skip' },
]
const allOptions = [{ label: 'Mixed choices', value: '', disabled: true }, ...options]
const allChoice = computed(() => {
  const first = choices.value.get(props.names[0]) ?? 'KeepBoth'
  return props.names.every(name => (choices.value.get(name) ?? 'KeepBoth') === first) ? first : ''
})

watch(() => [props.open, ...props.names], () => {
  if (props.open) choices.value = new Map(props.names.map((name): [string, Conflict] => [name, 'KeepBoth']))
}, { immediate: true })

function isConflict(value: string): value is Conflict {
  return value === 'KeepBoth' || value === 'Replace' || value === 'Skip'
}

function setChoice(name: string, value: string) {
  if (isConflict(value)) choices.value.set(name, value)
}

function setAll(value: string) {
  if (!isConflict(value)) return
  for (const name of props.names) choices.value.set(name, value)
}

async function upload() {
  if (!button.value || !props.names.length) return
  const selected: Record<string, Conflict> = Object.create(null)
  for (const name of props.names) selected[name] = choices.value.get(name) ?? 'KeepBoth'
  await press(button.value, () => {
    emit('choose', selected)
    emit('update:open', false)
  }, { lazy: true })
}
</script>

<template>
  <AppDialog :open="open" :labelledby="titleId" :data-size="names.length > 3 ? 'medium' : undefined"
    @update:open="emit('update:open', $event)">
    <h2 :id="titleId">Files already exist</h2>
    <p>Replace moves the existing file to the Recycle Bin on the host.</p>
    <div class="dialog-body conflict-body">
      <div v-if="names.length > 1" class="conflict-row conflict-all">
        <span>Choice for all</span>
        <SelectMenu :options="allOptions" :value="allChoice" label="Choice for all files" @update:value="setAll" />
      </div>
      <ul class="conflict-list">
        <li v-for="(name, index) in names" :key="index" class="conflict-row">
          <span class="conflict-name">{{ name }}</span>
          <SelectMenu :options="options" :value="choices.get(name) ?? 'KeepBoth'" :label="`Choice for ${name}`"
            @update:value="setChoice(name, $event)" />
        </li>
      </ul>
    </div>
    <div class="dialog-actions">
      <button class="secondary" type="button" data-close @click="emit('update:open', false)">Cancel</button>
      <button ref="button" class="primary" type="button" :disabled="!names.length" @click="upload">Upload</button>
    </div>
  </AppDialog>
</template>

<style scoped>
.conflict-body { display: grid; gap: 16px; }
.conflict-list { display: grid; gap: 12px; min-width: 0; margin: 0; padding: 0; list-style: none; }
.conflict-row { display: grid; grid-template-columns: minmax(0, 1fr) minmax(132px, auto); align-items: center; gap: 8px 12px; }
.conflict-all { padding-block-end: 12px; border-block-end: 1px solid var(--line); }
.conflict-name { min-width: 0; overflow-wrap: anywhere; }
@media (max-width: 480px) { .conflict-row { grid-template-columns: minmax(0, 1fr); } }
</style>
