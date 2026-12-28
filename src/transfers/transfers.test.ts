import { mount } from '@vue/test-utils'
import { expect, test, vi } from 'vitest'
import type { Api, Transfer } from '../api/api'
import { apiKey } from '../api/api'
import { sorted, stateText, timeLeft } from './transfer-text'
import TransferRow from './TransferRow.vue'

const row = (change: Partial<Transfer>): Transfer => ({ id: 1, direction: 'Download', name: 'a', state: 'Running', done: 0, total: 0, speed: 0, failures: [], ...change })

test('running first, waiting in turn, the rest newest first', () => {
  const states: Transfer['state'][] = ['Done', 'Waiting', 'Waiting', 'Running', 'Failed', 'Interrupted', 'Cancelled']
  expect(sorted(states.map((state, id) => row({ id, state }))).map(({ id }) => id)).toEqual([3, 1, 2, 5, 4, 6, 0])
})

test('states in words', () => {
  expect(timeLeft(row({ done: 0, total: 7_300, speed: 1 }))).toBe('2 h 2 min left')
  expect(timeLeft(row({ total: 10 }))).toBe('')
  expect(stateText(row({ done: 1024, total: 2048, speed: 512 }))).toBe('1.0 KB of 2.0 KB · 512 B/s · 2 s left')
  expect(stateText(row({ state: 'Done', done: 5, total: 5, failures: [{ path: 'b', error: 'x' }] }))).toBe('Done, but 1 not copied · 5 B')
})

test('the host sees transfers without actions; a guest gets the one that fits', async () => {
  const resumeTransfer = vi.fn(async () => {})
  const show = (transfer: Transfer) => mount(TransferRow, { props: { transfer, guest: transfer.guest && 'Kim' }, global: { provide: { [apiKey as symbol]: { resumeTransfer } as Partial<Api> } } })
  expect(show(row({ guest: 'g' })).find('button').exists()).toBe(false)
  const page = show(row({ state: 'Interrupted' }))
  expect(page.findAll('button').map((button) => button.attributes('title'))).toEqual(['Continue', 'Remove'])
  await page.get('button').trigger('click')
  expect(resumeTransfer).toHaveBeenCalledWith(1)
})
