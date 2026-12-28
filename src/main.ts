import { createApp } from 'vue'
import '@fontsource-variable/inter'
import './styles/index.css'
import { apiKey } from './api/api'
import type { Api } from './api/api'
import App from './App.vue'
import { createAppRouter } from './router'
import { trackKeyboard } from './ui/keyboard'
import { trackPlaceholders } from './ui/placeholders'
import { trackPressFocus } from './ui/press-focus'
import { trackSheetDrag } from './ui/sheet-drag'
import { trackTheme } from './ui/theme'

async function pickApi(): Promise<Api> {
  if (import.meta.env.DEV && !('__TAURI_INTERNALS__' in window)) return (await import('./api/demo')).demoApi()
  return (await import('./api/tauri')).tauriApi()
}

trackTheme()
trackPressFocus()
trackPlaceholders()
trackKeyboard()
trackSheetDrag()
void pickApi().then((api) => createApp(App).provide(apiKey, api).use(createAppRouter()).mount('#app'))
