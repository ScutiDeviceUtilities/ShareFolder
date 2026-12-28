<script setup lang="ts">
import { computed } from 'vue'
import Icon from '../ui/Icon.vue'
import SelectMenu from '../ui/SelectMenu.vue'
import { pressOnly } from '../ui/usePress'
import type { UploadKind } from './useFileActions'

const props = defineProps<{
  root: string
  path: string[]
  sort: string
  sortOptions: { label: string; value: string }[]
  busy: boolean
  canSelect: boolean
  full: boolean
  writing: boolean
  selected?: number
  usable: number
  all: boolean
}>()
const emit = defineEmits<{
  navigate: [path: string[]]
  sort: [value: string]
  refresh: [button: HTMLElement]
  select: []
  selectAll: []
  download: [button: HTMLElement]
  upload: [kind: UploadKind, button: HTMLElement]
  create: []
  rename: []
  move: []
  remove: []
}>()

const crumbs = computed(() => [props.root, ...props.path])
const selection = computed(() => props.selected !== undefined)
const canDownload = computed(() => props.usable > 0 && !props.busy)
const canEdit = computed(() => canDownload.value && !props.writing)

function show(event: MouseEvent, action: 'create' | 'rename' | 'move' | 'remove') {
  pressOnly(event.currentTarget as HTMLElement)
  switch (action) {
    case 'create': emit('create'); break
    case 'rename': emit('rename'); break
    case 'move': emit('move'); break
    case 'remove': emit('remove'); break
  }
}
</script>

<template>
  <div class="file-toolbar">
    <div class="row wrap spread path-line">
      <nav aria-label="Shared folder path">
        <ol class="crumbs file-crumbs">
          <li v-for="(part, index) in crumbs" :key="index">
            <Icon v-if="index === 0" name="folder" />
            <span v-if="index === path.length" class="crumb-name" aria-current="location">{{ part }}</span>
            <button v-else type="button" :title="part" @click="emit('navigate', path.slice(0, index))">
              <span class="crumb-name">{{ part }}</span>
            </button>
          </li>
        </ol>
      </nav>
      <div class="row wrap browse-actions">
        <SelectMenu :options="sortOptions" :value="sort" label="Sort by" :disabled="busy || !canSelect" @update:value="emit('sort', $event)" />
        <button class="icon-button" type="button" aria-label="Refresh" title="Refresh" :disabled="busy" @click="emit('refresh', $event.currentTarget as HTMLElement)">
          <Icon name="refresh" />
        </button>
        <button class="secondary" type="button" :aria-pressed="selection" :disabled="!selection && (busy || !canSelect)" @click="emit('select')">Select</button>
      </div>
    </div>
    <div v-if="selection" class="row wrap selection-actions">
      <p class="small muted" role="status">{{ selected }} selected<span v-if="usable !== selected"> · {{ usable }} available</span></p>
      <button class="secondary" type="button" :disabled="busy || !canSelect" @click="emit('selectAll')">{{ all ? 'Clear selection' : 'Select all shown' }}</button>
      <button class="primary" type="button" :disabled="!canDownload" @click="emit('download', $event.currentTarget as HTMLElement)">Download</button>
      <template v-if="full">
        <button class="secondary" type="button" :disabled="!canEdit || usable !== 1" @click="show($event, 'rename')">Rename</button>
        <button class="secondary" type="button" :disabled="!canEdit" @click="show($event, 'move')">Move</button>
        <button class="secondary error" type="button" :disabled="!canEdit" @click="show($event, 'remove')">Delete</button>
      </template>
    </div>
    <div v-else-if="full" class="row wrap">
      <button class="primary" type="button" :disabled="busy || writing" @click="emit('upload', 'files', $event.currentTarget as HTMLElement)">Upload files</button>
      <button class="secondary" type="button" :disabled="busy || writing" @click="emit('upload', 'folder', $event.currentTarget as HTMLElement)">Upload folder</button>
      <button class="secondary" type="button" :disabled="busy || writing" @click="show($event, 'create')">New folder</button>
    </div>
  </div>
</template>

<style scoped>
.file-toolbar { display: grid; min-width: 0; gap: 12px; }
.path-line { padding: 8px 10px 8px 12px; border-radius: var(--radius); background: var(--surface); }
.path-line nav { flex: 100 1 200px; min-width: 0; }
.file-crumbs { flex-wrap: wrap; overflow: visible; white-space: normal; }
.file-crumbs li { min-width: 0; max-width: 100%; }
.file-crumbs button { min-width: 0; padding-inline: 4px; text-align: start; }
.crumb-name { min-width: 0; overflow-wrap: anywhere; white-space: pre-wrap; unicode-bidi: isolate; }
.browse-actions { flex: none; }
.browse-actions > .select-menu { width: 138px; }
.browse-actions > .secondary[aria-pressed=true] { color: var(--accent); background: var(--accent-soft); }
.selection-actions > p { margin-inline-end: 4px; }
@media (max-width: 767px) {
  .file-crumbs button { min-height: 44px; }
  .browse-actions { flex: 1 1 auto; }
  .browse-actions > .select-menu { flex: 1 1 120px; width: auto; }
}
</style>
