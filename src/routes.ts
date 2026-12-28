import type { RouteRecordRaw } from 'vue-router'
import { HOME } from './app.config'
import MoreView from './views/MoreView.vue'
import NotFoundView from './views/NotFoundView.vue'
import SettingsView from './views/SettingsView.vue'
import ShareView from './views/ShareView.vue'
import TransfersView from './views/TransfersView.vue'

declare module 'vue-router' {
  interface RouteMeta {
    title?: string
  }
}

export const routes: RouteRecordRaw[] = [
  { path: '/', redirect: HOME },
  { path: '/share', component: ShareView, meta: { title: 'Share' } },
  { path: '/transfers', component: TransfersView, meta: { title: 'Transfers' } },
  { path: '/settings', component: SettingsView, meta: { title: 'Settings' } },
  { path: '/more', component: MoreView, meta: { title: 'More' } },
  { path: '/:pathMatch(.*)*', name: 'not-found', component: NotFoundView, meta: { title: 'Page not found' } },
]
