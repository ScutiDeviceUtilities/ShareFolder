import type { Entry, Page } from './api'

const PAGE = 500
const DAY = 86_400_000

function entry(name: string, kind: Entry['kind'], size = 0): Entry {
  return { name, kind, size, modified: Date.now() - (name.length % 30) * DAY }
}

const same = (a: string[], b: string[]) => a.length === b.length && a.every((part, index) => part === b[index])

/** The folder of the demo host, by path. */
export function demoFiles() {
  let folders: { path: string[]; entries: Entry[] }[] = [
    { path: [], entries: [
      entry('Documents', 'Folder'), entry('Photos', 'Folder'), entry('Empty', 'Folder'),
      entry('Quarterly report.pdf', 'File', 2_430_112), entry('Old projects', 'Link'), entry('notes.txt ', 'Unavailable'),
      entry(`${'a_very_long_name_without_any_space_'.repeat(4)}final.zip`, 'File', 5_368_709_120),
    ] },
    { path: ['Documents'], entries: [entry('Budget.xlsx', 'File', 48_200), entry('Letter.docx', 'File', 19_944)] },
    { path: ['Photos'], entries: Array.from({ length: 700 }, (_, index) => entry(`IMG_${String(index + 1).padStart(4, '0')}.jpg`, 'File', 3_000_000 + index * 1000)) },
    { path: ['Empty'], entries: [] },
  ]
  const folder = (path: string[]) => {
    const found = folders.find((item) => same(item.path, path))
    if (!found) throw new Error('This item is not there any more.')
    return found
  }
  const key = (name: string) => name.toLowerCase()
  const parent = (path: string[]) => folder(path.slice(0, -1))
  const take = (path: string[]) => {
    const { entries } = parent(path)
    const at = entries.findIndex(({ name }) => name === path.at(-1))
    if (at < 0) throw new Error('This item is not there any more.')
    return entries.splice(at, 1)[0]!
  }
  function add(path: string[], item: Entry) {
    const { entries } = parent(path)
    if (entries.some(({ name }) => key(name) === key(item.name))) throw new Error('An item with this name already exists.')
    entries.push(item)
  }
  const below = (path: string[], root: string[]) => same(path.slice(0, root.length), root)

  return {
    list(path: string[], after?: string): Page {
      const sorted = [...folder(path).entries].sort((a, b) => key(a.name).localeCompare(key(b.name)))
      const from = after === undefined ? 0 : sorted.findIndex(({ name }) => name === after) + 1
      const entries = sorted.slice(from, from + PAGE)
      return { entries, next: from + PAGE < sorted.length ? entries.at(-1)!.name : null }
    },
    has: (path: string[]) => parent(path).entries.some(({ name }) => key(name) === key(path.at(-1)!)),
    size: (path: string[]) => parent(path).entries.find(({ name }) => name === path.at(-1))?.size || 40_000_000,
    addFile: (path: string[], size: number) => add(path, entry(path.at(-1)!, 'File', size)),
    addFolder(path: string[]) {
      add(path, entry(path.at(-1)!, 'Folder'))
      folders.push({ path, entries: [] })
    },
    rename(from: string[], to: string[]) {
      const item = take(from)
      try {
        add(to, { ...item, name: to.at(-1)! })
      } catch (error) {
        parent(from).entries.push(item)
        throw error
      }
      for (const known of folders) if (below(known.path, from)) known.path = [...to, ...known.path.slice(from.length)]
    },
    remove(path: string[]) {
      take(path)
      folders = folders.filter((known) => !below(known.path, path))
    },
  }
}
