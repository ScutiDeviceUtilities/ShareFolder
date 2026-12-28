<script setup lang="ts">
import { computed } from 'vue'
import type { Entry } from '../api/api'
import DetailDialog from '../ui/DetailDialog.vue'
import type { RowAction } from '../ui/row-actions'
import { dateText, kindText, sizeText } from './file-text'

const props = defineProps<{
  entry: Entry
  note?: string
  download: (button: HTMLElement, rows: readonly Entry[], openFile?: boolean) => Promise<void>
}>()
const open = defineModel<boolean>('open', { required: true })

const actions = computed<RowAction[]>(() => props.entry.kind === 'File' ? [
  { id: 'download', label: 'Download', icon: 'download', primary: true, run: button => props.download(button, [props.entry]) },
  { id: 'open', label: 'Open', icon: 'file', primary: true, run: button => props.download(button, [props.entry], true) },
] : [])
</script>

<template>
  <DetailDialog v-model:open="open" :title="entry.name" :note="note" :actions="actions" class="file-details">
    <dt>Type</dt><dd>{{ kindText(entry) }}</dd>
    <dt>Size</dt><dd>{{ entry.kind === 'File' ? sizeText(entry.size) : '—' }}</dd>
    <dt>Date changed</dt><dd>{{ entry.kind === 'Unavailable' ? '—' : dateText(entry.modified) }}</dd>
  </DetailDialog>
</template>

<style scoped>
.file-details :deep(h2) { white-space: pre-wrap; unicode-bidi: isolate; }
</style>
