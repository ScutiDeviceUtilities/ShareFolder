import { expect, test } from 'vitest'
import { createMemoryHistory } from 'vue-router'
import { NAV } from './app.config'
import { createAppRouter } from './router'

test('every navigation item has a page', () => {
  const router = createAppRouter(createMemoryHistory())
  for (const { to } of NAV) expect(router.resolve(to).name, to).not.toBe('not-found')
})

test('an unknown address says so', async () => {
  const router = createAppRouter(createMemoryHistory())
  await router.push('/nope')
  expect(document.title).toBe('Page not found · ShareFolder')
})
