<script setup lang="ts">
import { computed, ref, shallowRef, watch } from 'vue'
import { useApi } from '../api/api'
import type { Entry, Session } from '../api/api'
import ConflictDialog from '../files/ConflictDialog.vue'
import FileDetails from '../files/FileDetails.vue'
import FileToolbar from '../files/FileToolbar.vue'
import MoveDialog from '../files/MoveDialog.vue'
import { dateText, nameError, sizeText } from '../files/file-text'
import { canUseEntry, useFileActions } from '../files/useFileActions'
import { useFolder } from '../files/useFolder'
import PhoneHead from '../shell/PhoneHead.vue'
import ConfirmDialog from '../ui/ConfirmDialog.vue'
import DataTable from '../ui/DataTable.vue'
import FieldDialog from '../ui/FieldDialog.vue'
import type { Column } from '../ui/columns'
import { usePicked } from '../ui/usePicked'

const props = defineProps<{ session: Extract<Session, { mode: 'joined' }> }>()
const api = useApi()
const folder = useFolder(api)
const { path, entries, loading, more, error, open, loadAll } = folder
const { full, writing, edit, closeEdit, newFolder, renameItem, beginBatch, saveName, moveItems, deleteItems,
  chooseUpload, confirmUpload, download, rowActions, refreshFolder, showMore, leave } = useFileActions(api, folder, () => props.session.access)

const key = (entry: Entry) => entry.name
const columns: Column<Entry>[] = [
  { id: 'name', label: 'Name', width: 145, text: key },
  { id: 'size', label: 'Size', width: 88, text: entry => entry.kind === 'File' ? sizeText(entry.size) : '—' },
  { id: 'modified', label: 'Date changed', width: 192, text: entry => entry.kind === 'Unavailable' ? '—' : dateText(entry.modified) },
]
const names = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' })
const compareNames = (a: Entry, b: Entry) => names.compare(a.name, b.name) || (a.name < b.name ? -1 : Number(a.name > b.name))
const orders = [
  { value: 'name-asc', label: 'Name A–Z', compare: compareNames },
  { value: 'name-desc', label: 'Name Z–A', compare: (a: Entry, b: Entry) => compareNames(b, a) },
  { value: 'size-asc', label: 'Smallest first', compare: (a: Entry, b: Entry) => a.size - b.size },
  { value: 'size-desc', label: 'Largest first', compare: (a: Entry, b: Entry) => b.size - a.size },
  { value: 'date-desc', label: 'Newest first', compare: (a: Entry, b: Entry) => b.modified - a.modified },
  { value: 'date-asc', label: 'Oldest first', compare: (a: Entry, b: Entry) => a.modified - b.modified },
]
const order = shallowRef(orders[0])
const sortingPath = shallowRef<string[]>()
const busy = computed(() => loading.value || sortingPath.value === path.value)
const sortedRows = computed(() => entries.value?.slice().sort((a, b) => {
  const group = Number(b.kind === 'Folder') - Number(a.kind === 'Folder')
  return group || order.value.compare(a, b) || compareNames(a, b)
}))

async function changeSort(value: string) {
  const next = orders.find(option => option.value === value)
  if (!next || busy.value || next === order.value) return
  if (!more.value) {
    order.value = next
    return
  }
  const current = path.value
  sortingPath.value = current
  try {
    await loadAll()
    if (path.value === current && !loading.value && !error.value && !more.value) order.value = next
  } finally {
    if (sortingPath.value === current) sortingPath.value = undefined
  }
}

const { picked, chosen, all, toggle, toggleAll, start, stop } = usePicked(() => sortedRows.value, key)
const usable = computed(() => chosen.value.filter(canUseEntry))
function toggleSelection() { if (picked.value) stop(); else start() }

const details = shallowRef<Entry>()
const detailsOpen = ref(false)
const deleting = computed(() => edit.value?.kind === 'delete' ? edit.value.items : [])

function rowNote(entry: Entry) {
  switch (entry.kind) {
    case 'Folder': return 'Folder'
    case 'Link': return 'This link cannot be followed.'
    case 'Unavailable': return 'The host could not open this item.'
    default: return ''
  }
}

function openRow(entry: Entry) {
  if (entry.kind === 'Folder') void open([...path.value, entry.name])
  else {
    details.value = entry
    detailsOpen.value = true
  }
}

function closeName() {
  if (edit.value?.kind === 'rename' || edit.value?.kind === 'create') closeEdit()
}

watch(path, () => {
  stop()
  detailsOpen.value = false
  details.value = undefined
}, { flush: 'sync' })
watch([() => props.session.host.id, () => props.session.folder], () => { void open([]) }, { immediate: true })
</script>

<template>
  <PhoneHead title="Files" />
  <section class="page files-page" aria-label="Shared files">
    <header class="head">
      <div class="host-name">
        <p class="small muted">Connected to</p>
        <h2>{{ session.host.name }}</h2>
      </div>
      <div class="row connection-actions">
        <span class="badge" :class="{ positive: full }">{{ full ? 'Full access' : 'View only' }}</span>
        <button class="secondary" type="button" @click="leave($event.currentTarget as HTMLElement)">Leave</button>
      </div>
    </header>

    <FileToolbar :root="session.folder" :path="path" :sort="order.value" :sort-options="orders" :busy="busy"
      :can-select="!!sortedRows?.length" :full="full" :writing="writing" :selected="picked ? chosen.length : undefined"
      :usable="usable.length" :all="all" @navigate="open" @sort="changeSort" @refresh="refreshFolder"
      @select="toggleSelection" @select-all="toggleAll" @download="download($event, usable)"
      @upload="chooseUpload" @create="newFolder" @rename="renameItem(usable[0])"
      @move="beginBatch('move', usable)" @remove="beginBatch('delete', usable)" />

    <p v-if="error && !busy" class="alert" data-tone="error" role="alert">{{ error }}</p>
    <DataTable label="Files" :columns="columns" :rows="busy ? undefined : (sortedRows ?? [])" :row-key="key"
      :note="rowNote" :actions="rowActions" :open="openRow" :picked="picked" @pick="toggle" />
    <p v-if="!busy && !error && !more && !sortedRows?.length" class="muted empty">This folder is empty.</p>
    <div v-if="more" class="pager">
      <button class="secondary" type="button" :disabled="busy" @click="showMore($event.currentTarget as HTMLElement)">Show more</button>
    </div>

    <FileDetails v-if="details" v-model:open="detailsOpen" :entry="details" :note="rowNote(details)" :download="download" />
    <template v-if="full">
      <FieldDialog label="Name" :check="nameError" :open="edit?.kind === 'create' || edit?.kind === 'rename'" :value="edit?.kind === 'rename' ? edit.item.name : ''"
        :title="edit?.kind === 'rename' ? 'Rename item' : 'New folder'" :action="edit?.kind === 'rename' ? 'Rename' : 'Create folder'"
        :work="saveName" @update:open="!$event && closeName()" />
      <MoveDialog :open="edit?.kind === 'move'" :from="edit?.kind === 'move' ? edit.parent : path" :root="session.folder"
        :items="edit?.kind === 'move' ? edit.items : []" :work="moveItems" @update:open="!$event && closeEdit('move')" />
      <ConfirmDialog :open="edit?.kind === 'delete'" :title="deleting.length > 1 ? `Delete ${deleting.length} items?` : 'Delete item?'"
        action="Delete" :work="deleteItems" @update:open="!$event && closeEdit('delete')">
        <bdi v-if="deleting.length === 1" class="delete-name">{{ deleting[0].name }}</bdi>
        Goes to the Recycle Bin of <bdi>{{ session.host.name }}</bdi>.
      </ConfirmDialog>
      <ConflictDialog :open="edit?.kind === 'conflict'" :names="edit?.kind === 'conflict' ? edit.plan.conflicts : []"
        @choose="confirmUpload" @update:open="!$event && closeEdit('conflict')" />
    </template>
  </section>
</template>

<style scoped>
.files-page { width: 100%; }
.host-name { overflow-wrap: anywhere; }
.host-name h2 { font-size: 18px; unicode-bidi: isolate; }
.head > .connection-actions { flex: none; }
.files-page :deep(.data-table .row-open), .delete-name { max-width: 100%; overflow-wrap: anywhere; white-space: pre-wrap; unicode-bidi: isolate; }
.delete-name { display: block; margin-block-end: 4px; font-weight: 600; }
.empty { padding: 12px var(--gutter); text-align: center; }
</style>
