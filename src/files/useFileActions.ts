import { computed, onScopeDispose, ref, shallowRef, watch } from 'vue'
import type { Access, Api, Conflict, Entry, UploadPlan } from '../api/api'
import { errorText } from '../lib/format'
import type { RowAction } from '../ui/row-actions'
import { toast } from '../ui/toast'
import { press, pressOnly } from '../ui/usePress'
import type { PressOptions } from '../ui/usePress'
import type { useFolder } from './useFolder'

export type UploadKind = Parameters<Api['pickUpload']>[0]

type BatchEdit = { kind: 'move' | 'delete'; items: Entry[] }
type Edit = { kind: 'create' } | { kind: 'rename'; item: Entry } | BatchEdit | { kind: 'conflict'; plan: UploadPlan }
type Parent = { parent: string[] }

export const canUseEntry = (entry: Entry) => entry.kind === 'File' || entry.kind === 'Folder'

export function samePath(a: string[], b: string[]) {
  return a.length === b.length && a.every((part, index) => part.toLowerCase() === b[index].toLowerCase())
}

export function insideMovedFolder(from: string[], items: Entry[], into: string[]) {
  return into.length > from.length && samePath(from, into.slice(0, from.length))
    && items.some(item => item.kind === 'Folder' && item.name.toLowerCase() === into[from.length].toLowerCase())
}

function asError(caught: unknown) {
  return new Error((typeof caught === 'string' ? caught : errorText(caught)) || 'Something went wrong.')
}

export function useFileActions(api: Api, folder: ReturnType<typeof useFolder>, access: () => Access) {
  const full = computed(() => access() === 'Full')
  const writing = ref(false)
  const edit = shallowRef<Edit & Parent>()
  let alive = true
  let accessVersion = 0

  function closeEdit(kind?: Edit['kind']) {
    if (kind === undefined || edit.value?.kind === kind) edit.value = undefined
  }

  watch(access, next => {
    accessVersion++
    closeEdit()
    toast(next === 'Full' ? 'Access changed to Full access.' : 'Access changed to View only.')
  }, { flush: 'sync' })
  watch(folder.path, () => closeEdit(), { flush: 'sync' })
  onScopeDispose(() => { alive = false })

  function begin(next: Edit) {
    if (full.value && !writing.value && !edit.value) edit.value = { ...next, parent: folder.path.value }
  }

  function newFolder() { begin({ kind: 'create' }) }
  function renameItem(item?: Entry) {
    if (item && canUseEntry(item)) begin({ kind: 'rename', item })
  }
  function beginBatch(kind: BatchEdit['kind'], rows: readonly Entry[]) {
    const items = rows.filter(canUseEntry)
    if (items.length) begin({ kind, items })
  }

  function guard(parent: string[]) {
    const version = accessVersion
    return () => alive && full.value && version === accessVersion && folder.path.value === parent
  }

  async function write(current: () => boolean, work: () => Promise<void>) {
    if (writing.value) throw new Error('Another change is in progress.')
    if (!current()) throw new Error('This folder can no longer be edited.')
    writing.value = true
    try { await work() }
    catch (caught) { throw asError(caught) }
    finally { writing.value = false }
  }

  async function refreshHere(parent: string[]) {
    if (alive && folder.path.value === parent) await folder.refresh()
  }

  async function saveName(name: string) {
    const request = edit.value
    if (request?.kind !== 'create' && request?.kind !== 'rename') return
    const { parent } = request
    await write(guard(parent), async () => {
      if (request.kind === 'create') await api.createFolder([...parent, name])
      else if (name !== request.item.name) await api.rename([...parent, request.item.name], [...parent, name])
      else return
      await refreshHere(parent)
    })
  }

  async function applyBatch(request: BatchEdit & Parent, apply: (name: string) => Promise<void>) {
    const { items, parent, kind } = request
    const current = guard(parent)
    await write(current, async () => {
      const failed: Entry[] = []
      let firstError = ''
      let changed = false
      for (const item of items) {
        if (!current()) break
        try {
          await apply(item.name)
          changed = true
        } catch (caught) {
          failed.push(item)
          if (!firstError) firstError = `${item.name}: ${asError(caught).message}`
        }
      }
      if (changed) await refreshHere(parent)
      if (!failed.length || !current()) return
      if (edit.value === request) edit.value = { ...request, items: failed }
      if (failed.length === 1) throw new Error(firstError)
      throw new Error(`${failed.length} items could not be ${kind === 'move' ? 'moved' : 'deleted'}. ${firstError}`)
    })
  }

  async function moveItems(into: string[]) {
    const request = edit.value
    if (request?.kind !== 'move') return
    if (samePath(request.parent, into) || insideMovedFolder(request.parent, request.items, into)) {
      throw new Error('Choose a different destination folder.')
    }
    await applyBatch(request, name => api.rename([...request.parent, name], [...into, name]))
  }

  async function deleteItems() {
    const request = edit.value
    if (request?.kind === 'delete') await applyBatch(request, name => api.remove([...request.parent, name]))
  }

  async function queueUpload(plan: UploadPlan, parent: string[], current: () => boolean, choices?: Record<string, Conflict>) {
    if (!current()) return
    const selected: Record<string, Conflict> = Object.create(null)
    for (const name of plan.conflicts) {
      const choice = choices?.[name]
      selected[name] = choice === 'Replace' || choice === 'Skip' ? choice : 'KeepBoth'
    }
    await api.upload(plan.id, selected)
    if (!current()) return
    if (plan.names.every(name => selected[name] === 'Skip')) {
      toast('No items queued for upload.')
      return
    }
    toast('Upload queued. See Transfers for progress.', 'positive')
    await refreshHere(parent)
  }

  async function chooseUpload(kind: UploadKind, button: HTMLElement) {
    if (!full.value || writing.value || edit.value) return
    pressOnly(button)
    const parent = folder.path.value
    const current = guard(parent)
    try {
      await write(current, async () => {
        const plan = await api.pickUpload(kind, parent)
        if (!plan || !current()) return
        if (plan.conflicts.length) edit.value = { parent, kind: 'conflict', plan }
        else await queueUpload(plan, parent, current)
      })
    } catch (caught) {
      if (current()) toast(asError(caught).message, 'error')
    }
  }

  async function confirmUpload(choices: Record<string, Conflict>) {
    const request = edit.value
    if (request?.kind !== 'conflict') return
    const { parent, plan } = request
    const current = guard(parent)
    try { await write(current, () => queueUpload(plan, parent, current, choices)) }
    catch (caught) { if (current()) toast(asError(caught).message, 'error') }
  }

  async function reportPress(button: HTMLElement, work: () => Promise<void>, options?: PressOptions) {
    const result = await press(button, async () => {
      try { await work() } catch (caught) { throw asError(caught) }
    }, options)
    if (alive && result && !result.ok) toast(asError(result.error).message, 'error')
    return result?.ok === true
  }

  async function download(button: HTMLElement, rows: readonly Entry[], openFile = false) {
    const parent = folder.path.value
    const items = rows.filter(canUseEntry).map(item => ({ path: [...parent, item.name], kind: item.kind }))
    if (!items.length || (openFile && (items.length !== 1 || items[0].kind !== 'File'))) return
    const queued = await reportPress(button, () => api.download(items, openFile), feedback(button, 'Queued', 'Added to Transfers'))
    if (!queued || !alive) return
    toast(openFile ? 'The file will open after it downloads.' : 'Download queued. See Transfers for progress.', 'positive')
  }

  function rowActions(item: Entry): RowAction[] {
    if (!canUseEntry(item)) return []
    const actions: RowAction[] = [{ id: 'download', label: 'Download', icon: 'download', run: button => download(button, [item]) }]
    if (full.value) {
      const disabled = writing.value
      actions.push(
        { id: 'rename', label: 'Rename', icon: 'edit', disabled, run: () => renameItem(item) },
        { id: 'move', label: 'Move', icon: 'folder', disabled, run: () => beginBatch('move', [item]) },
        { id: 'delete', label: 'Delete', icon: 'trash', disabled, danger: true, run: () => beginBatch('delete', [item]) },
      )
    }
    return actions
  }

  function feedback(button: HTMLElement, done: string, tip = done): PressOptions {
    return { done: button.classList.contains('icon-button') ? 'check' : done, tip }
  }

  function browsePress(button: HTMLElement, work: () => Promise<void>, done: string) {
    const parent = folder.path.value
    return press(button, async () => {
      await work()
      if (folder.path.value === parent && folder.error.value) throw new Error(folder.error.value)
    }, feedback(button, done))
  }

  const refreshFolder = (button: HTMLElement) => browsePress(button, folder.refresh, 'Refreshed')
  const showMore = (button: HTMLElement) => browsePress(button, folder.loadMore, 'Loaded')
  const leave = (button: HTMLElement) => reportPress(button, () => api.leave(), { loading: 'Leaving' })

  return { full, writing, edit, closeEdit, newFolder, renameItem, beginBatch, saveName, moveItems, deleteItems,
    chooseUpload, confirmUpload, download, rowActions, refreshFolder, showMore, leave }
}
