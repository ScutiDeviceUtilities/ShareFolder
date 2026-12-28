import { computed, ref } from 'vue'
import type { Api, Entry } from '../api/api'
import { errorText } from '../lib/format'

export function useFolder(api: Api) {
  const path = ref<string[]>([])
  const entries = ref<Entry[]>()
  const cursor = ref<string | null>(null)
  const more = computed(() => cursor.value !== null)
  const loading = ref(false)
  const error = ref('')
  let generation = 0
  let active: Promise<void> | undefined
  let usedCursors = new Set<string>()

  function run(token: number, work: () => Promise<void>): Promise<void> {
    loading.value = true
    error.value = ''
    const request = (async () => {
      try {
        await work()
      } catch (caught) {
        if (token === generation) {
          error.value = (typeof caught === 'string' ? caught : errorText(caught)) || 'Something went wrong.'
        }
      } finally {
        if (token === generation) {
          loading.value = false
          active = undefined
        }
      }
    })()
    active = request
    return request
  }

  function firstPage(): Promise<void> {
    const token = ++generation
    const folder = [...path.value]
    return run(token, async () => {
      const page = await api.list(folder)
      if (token !== generation) return
      entries.value = [...page.entries]
      cursor.value = page.next
      usedCursors = new Set()
    })
  }

  function open(folder: string[]): Promise<void> {
    path.value = [...folder]
    entries.value = undefined
    cursor.value = null
    usedCursors = new Set()
    return firstPage()
  }

  function refresh(): Promise<void> {
    return firstPage()
  }

  function loadMore(): Promise<void> {
    if (active) return active
    if (cursor.value === null || entries.value === undefined) return Promise.resolve()
    const token = generation
    const folder = [...path.value]
    const after = cursor.value
    return run(token, async () => {
      const page = await api.list(folder, after)
      if (token !== generation) return
      if (page.next !== null && (page.next === after || usedCursors.has(page.next))) {
        throw new Error('The folder returned an invalid continuation.')
      }
      usedCursors.add(after)
      entries.value = [...(entries.value ?? []), ...page.entries]
      cursor.value = page.next
    })
  }

  async function loadAll(): Promise<void> {
    const token = generation
    while (token === generation) {
      if (active) {
        await active
        if (token !== generation || error.value) return
      }
      if (!more.value || entries.value === undefined) return
      await loadMore()
      if (error.value) return
    }
  }

  return { path, entries, more, loading, error, open, refresh, loadMore, loadAll }
}
