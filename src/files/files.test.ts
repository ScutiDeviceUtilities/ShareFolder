import { mount } from '@vue/test-utils'
import { expect, test } from 'vitest'
import type { Api, Page } from '../api/api'
import SelectMenu from '../ui/SelectMenu.vue'
import ConflictDialog from './ConflictDialog.vue'
import { nameError, sizeText } from './file-text'
import { useFolder } from './useFolder'

const entry = (name: string) => ({ name, kind: 'File' as const, size: 1, modified: 0 })

test('sizes and names', () => {
  expect([0, 1023, 1536, 5_368_709_120].map(sizeText)).toEqual(['0 B', '1023 B', '1.5 KB', '5.0 GB'])
  for (const bad of ['', 'a/b', 'a.', 'a ', 'con.txt', 'x.sharefolder-part']) expect(nameError(bad), bad).not.toBe('')
  for (const good of ['a.txt', '.gitignore', 'console']) expect(nameError(good), good).toBe('')
})

test('an answer for a folder that was left is dropped, and pages add up', async () => {
  const waiting = new Map<string, (page: Page) => void>()
  const list = (path: string[], after = '') => new Promise<Page>((done) => { waiting.set(path.join('/') + after, done) })
  const folder = useFolder({ list } as unknown as Api)
  const slow = folder.open(['slow'])
  const now = folder.open(['now'])
  waiting.get('now')!({ entries: [entry('a')], next: 'a' })
  await now
  waiting.get('slow')!({ entries: [entry('wrong')], next: null })
  await slow
  expect(folder.entries.value!.map(({ name }) => name)).toEqual(['a'])
  const all = folder.loadAll()
  await Promise.resolve()
  waiting.get('nowa')!({ entries: [entry('b')], next: null })
  await all
  expect([folder.entries.value!.length, folder.more.value, folder.loading.value]).toEqual([2, false, false])
})

test('each name has its own choice; keep both is the default', async () => {
  const page = mount(ConflictDialog, { props: { open: true, names: ['a.txt', '__proto__'] }, global: { stubs: { AppDialog: { template: '<div><slot /></div>' } } } })
  page.findAllComponents(SelectMenu)[2]!.vm.$emit('update:value', 'Skip')
  await page.get('button.primary').trigger('click')
  await expect.poll(() => page.emitted('choose')).toBeTruthy()
  expect(Object.entries(page.emitted('choose')![0]![0] as object)).toEqual([['a.txt', 'KeepBoth'], ['__proto__', 'Skip']])
})
