<script setup lang="ts">
import { computed, ref, useId, watch } from 'vue'
import { useApi } from '../api/api'
import type { Entry } from '../api/api'
import AppDialog from '../ui/AppDialog.vue'
import DataTable from '../ui/DataTable.vue'
import type { Column } from '../ui/columns'
import Icon from '../ui/Icon.vue'
import { press } from '../ui/usePress'
import { insideMovedFolder, samePath } from './useFileActions'
import { useFolder } from './useFolder'

const props = defineProps<{
  open: boolean
  root: string
  from: string[]
  items: Entry[]
  work: (path: string[]) => Promise<void>
}>()
const emit = defineEmits<{ 'update:open': [open: boolean] }>()
const { path, entries, loading, error, more, open: load, refresh, loadMore } = useFolder(useApi())

const id = useId()
const moving = ref(false)
const button = ref<HTMLButtonElement>()
const moveError = ref('')
const columns: Column<Entry>[] = [{ id: 'name', label: 'Folder', width: 160, text: entry => entry.name }]
const key = (entry: Entry) => entry.name
const folders = computed(() => entries.value?.filter(entry => entry.kind === 'Folder' && !blocked([...path.value, entry.name])))
const canMove = computed(() => props.open && !!entries.value && !loading.value && !error.value && !moving.value
  && props.items.length > 0 && !samePath(path.value, props.from) && !blocked(path.value))
let opening = 0

watch(() => props.open, isOpen => {
  opening++
  if (isOpen) {
    moveError.value = ''
    void load(props.from)
  }
}, { immediate: true })

function blocked(into: string[]) { return insideMovedFolder(props.from, props.items, into) }

function browse(into: string[]) {
  if (props.open && !moving.value && !blocked(into)) {
    moveError.value = ''
    void load(into)
  }
}

function openFolder(entry: Entry) { browse([...path.value, entry.name]) }

async function submit() {
  const submitButton = button.value
  if (!canMove.value || !submitButton) return
  const current = opening
  const into = [...path.value]
  moving.value = true
  moveError.value = ''
  try {
    await press(submitButton, async () => {
      try {
        await props.work(into)
        if (props.open && opening === current) emit('update:open', false)
      } catch (caught) {
        if (props.open && opening === current) moveError.value = caught instanceof Error ? caught.message : 'Could not move the items.'
        throw caught
      }
    }, { lazy: true })
  } finally {
    moving.value = false
  }
}
</script>

<template>
  <AppDialog :open="open" :labelledby="id" :dismissible="!moving" data-size="medium" @update:open="emit('update:open', $event)">
    <h2 :id="id">Move items</h2>
    <div class="dialog-body">
      <p class="muted">Choose a different destination folder for {{ items.length === 1 ? 'the selected item' : `${items.length} items` }}.</p>
      <div class="row wrap">
        <button class="secondary" type="button" :disabled="!path.length || moving" @click="browse(path.slice(0, -1))">Up one level</button>
        <p class="row small destination"><Icon name="folder" /><span>{{ [root, ...path].join(' › ') }}</span></p>
      </div>
      <DataTable label="Destination folders" :columns="columns" :rows="loading ? undefined : (folders ?? [])" :row-key="key" :open="openFolder" :inert="moving" />
      <p v-if="!loading && !error && !more && !folders?.length" class="muted small">No destination folders inside this folder.</p>
      <p v-if="error" class="field-error" role="alert">{{ error }}</p>
      <div v-if="more || error" class="row">
        <button v-if="error" class="secondary" type="button" :disabled="loading || moving" @click="refresh">Retry</button>
        <button v-else class="secondary" type="button" :disabled="loading || moving" @click="loadMore">Show more</button>
      </div>
    </div>
    <p v-if="moveError" class="field-error" role="alert">{{ moveError }}</p>
    <div class="dialog-actions">
      <button class="secondary" type="button" data-close autofocus :disabled="moving" @click="emit('update:open', false)">Cancel</button>
      <button ref="button" class="primary" type="button" :disabled="!canMove" data-widest="Move here...&#10;Failed" @click="submit">Move here</button>
    </div>
  </AppDialog>
</template>

<style scoped>
.destination { flex: 1 1 180px; }
.destination > span, :deep(.data-table .row-open) { min-width: 0; max-width: 100%; overflow-wrap: anywhere; white-space: pre-wrap; unicode-bidi: isolate; }
</style>
