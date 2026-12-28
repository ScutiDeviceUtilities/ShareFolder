import { createRouter, createWebHashHistory } from 'vue-router'
import type { Router, RouterHistory } from 'vue-router'
import { APP } from './app.config'
import { routes } from './routes'

export function createAppRouter(history: RouterHistory = createWebHashHistory()): Router {
  const router = createRouter({ history, routes })
  router.afterEach((to, _from, failure) => {
    document.documentElement.classList.remove('hydrating')
    if (!failure) document.title = `${to.meta.title} · ${APP.name}`
  })
  return router
}
