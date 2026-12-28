import { mount } from '@vue/test-utils'
import { expect, test } from 'vitest'
import RadarPanel from './RadarPanel.vue'
import { placeFor, type Place } from './radar-place'

test('twelve people never overlap, and a place depends on the id', () => {
  const taken: Place[] = []
  for (let index = 0; index < 12; index++) taken.push(placeFor(`person ${index}`, taken)!)
  for (const a of taken) for (const b of taken) if (a !== b) expect(Math.hypot(a.x - b.x, a.y - b.y)).toBeGreaterThan(0.3)
  expect(placeFor('one more', taken)).toBeUndefined()
  expect(placeFor('Kim', [])).toBe(placeFor('Kim', []))
})

test('people keep their place while others come and go; a name is only text', async () => {
  const kim = { id: 'k', name: '<img src=x onerror=alert(1)>', avatar: 1 }
  const others = Array.from({ length: 13 }, (_, index) => ({ id: `o${index}`, name: `Other ${index}`, avatar: 0 }))
  const page = mount(RadarPanel, { props: { people: [others[0]!, kim], label: 'Hosts', empty: 'Nobody yet' } })
  const place = () => page.findAll('li').find((item) => item.text().includes('onerror'))!.attributes('style')
  const before = place()
  await page.setProps({ people: [kim, ...others] })
  expect(place()).toBe(before)
  expect(page.findAll('li')).toHaveLength(14)
  expect(page.findAll('li.placed')).toHaveLength(12)
  expect(page.find('img').exists()).toBe(false)
  await page.findAll('li button')[0]!.trigger('click')
  expect(page.emitted('press')).toHaveLength(1)
  await page.setProps({ people: [] })
  expect(page.text()).toContain('Nobody yet')
})
