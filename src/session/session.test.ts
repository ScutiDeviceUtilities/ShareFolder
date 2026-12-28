import { mount } from '@vue/test-utils'
import type { Component } from 'vue'
import { expect, test, vi } from 'vitest'
import type { Api, Session } from '../api/api'
import { apiKey } from '../api/api'
import { demoApi } from '../api/demo'
import { toasts } from '../ui/toast'
import HostView from '../views/HostView.vue'
import JoinView from '../views/JoinView.vue'
import { addressError } from './address'
import CloseDialog from './CloseDialog.vue'

const stubs = { AppDialog: { props: ['open'], template: '<div v-if="open" class="dialog"><slot /></div>' } }
const show = (view: Component, api: Partial<Api>, props: Record<string, unknown> = {}) =>
  mount(view, { props, global: { stubs, provide: { [apiKey as symbol]: { ...demoApi(), ...api } } } })

const bad = '<img src=x onerror=alert(1)>'
const request = (id: string, name = bad) => ({ id, name, avatar: 1, address: '192.168.1.21', code: '482 915' })
const hosting = (...ids: string[]): Session => ({ mode: 'hosting', folder: 'Projects', addresses: ['192.168.1.10'], requests: ids.map((id) => request(id)), guests: [] })

test('a request gets view only unless the host picks more, and null on decline', async () => {
  const answer = vi.fn(async () => {})
  const page = show(HostView, { answer }, { session: hosting('a', 'b') })
  const ask = async (index: number) => { await page.findAll('.radar-person')[index]!.trigger('click') }
  await ask(0)
  expect(page.get('.dialog').text()).toContain(bad)
  expect(page.find('img').exists()).toBe(false)
  await page.get('.dialog .primary').trigger('click')
  await expect.poll(() => answer.mock.calls).toEqual([['a', 'ViewOnly']])

  await page.setProps({ session: hosting('b') })
  expect(page.find('.dialog').exists()).toBe(false)
  expect(toasts).toHaveLength(0)
  await ask(0)
  await page.findAll('.dialog input')[1]!.setValue()
  await page.get('.dialog [data-decline]').trigger('click')
  await expect.poll(() => answer.mock.calls.at(-1)).toEqual(['b', null])
})

test('a request that ends closes its dialog and says so', async () => {
  const page = show(HostView, {}, { session: hosting('a') })
  await page.get('.radar-person').trigger('click')
  await page.setProps({ session: hosting() })
  expect(page.find('.dialog').exists()).toBe(false)
  expect(toasts.at(-1)?.text).toContain('no longer waiting')
})

test('waiting keeps the hosts on the radar, and a refusal shows its reason each time', async () => {
  const host = { id: 'h', name: 'Andrea', avatar: 1 }
  const looking = (reason?: string): Session => ({ mode: 'looking', hosts: [host], publicNetwork: false, reason })
  const page = show(JoinView, {}, { session: looking() })
  for (let round = 0; round < 2; round++) {
    await page.setProps({ session: { mode: 'waiting', host } })
    expect(page.get('.dialog').find('.code').exists()).toBe(false)
    await page.setProps({ session: { mode: 'waiting', host, code: '482 915' } })
    expect(page.get('.dialog').text()).toContain('482 915')
    expect(page.findAll('.radar-person')).toHaveLength(1)
    expect(page.find('.alert').exists()).toBe(false)
    await page.setProps({ session: looking('Declined.') })
    expect(page.find('.dialog').exists()).toBe(false)
    expect(page.get('.alert').text()).toContain('Declined.')
    await page.get('.alert .icon-button').trigger('click')
    expect(page.find('.alert').exists()).toBe(false)
  }
})

test('closing asks first', async () => {
  let ask = () => {}
  const quit = vi.fn(async () => {})
  const page = show(CloseDialog, { quit, onCloseAsked: (show) => { ask = show; return () => {} } })
  expect(page.find('.dialog').exists()).toBe(false)
  ask()
  await page.vm.$nextTick()
  await page.get('.dialog button.error').trigger('click')
  await expect.poll(() => quit.mock.calls.length).toBe(1)
})

test('addresses', () => {
  for (const good of ['192.168.1.10', ' 10.0.0.1:26517 ']) expect(addressError(good), good).toBe('')
  for (const wrong of ['', 'laptop', '192.168.1', '192.168.1.300', '192.168.1.5:0', '192.168.1.5:70000', '::1']) expect(addressError(wrong), wrong).not.toBe('')
})
