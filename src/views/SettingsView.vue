<script setup lang="ts">
import { computed, onMounted, ref, shallowRef } from 'vue'
import { version } from '../../package.json'
import type { Settings } from '../api/api'
import { useApi } from '../api/api'
import { errorText } from '../lib/format'
import PersonAvatar from '../session/PersonAvatar.vue'
import { useTransfers } from '../session/useTransfers'
import AlertBox from '../ui/AlertBox.vue'
import { theme } from '../ui/theme'
import { toast } from '../ui/toast'
import { press } from '../ui/usePress'

const LONGEST_NAME = 32
const AVATARS = 8

const api = useApi()
const { transfers } = useTransfers()
const saved = shallowRef<Settings>()
const loadError = ref('')
const name = ref('')
const saveError = ref('')

onMounted(async () => {
  try {
    saved.value = await api.settings()
    name.value = saved.value.name
  } catch (caught) { loadError.value = errorText(caught) }
})

const nameError = computed(() => {
  const length = [...name.value.trim()].length
  if (!length) return 'Enter a name.'
  return length > LONGEST_NAME ? `Use ${LONGEST_NAME} characters or fewer.` : ''
})
const canSave = computed(() => !!saved.value && !nameError.value && name.value.trim() !== saved.value.name)

async function save(change: Partial<Settings>) {
  const before = saved.value!
  saved.value = { ...before, ...change }
  try { await api.saveSettings(saved.value) }
  catch (caught) {
    saved.value = before
    throw caught
  }
}

const saveButton = ref<HTMLButtonElement>()
async function saveName() {
  if (!canSave.value) return
  const next = name.value.trim()
  const result = await press(saveButton.value!, () => save({ name: next }), { lazy: true, done: 'Saved' })
  saveError.value = result && !result.ok ? errorText(result.error) : ''
}

async function pickAvatar(avatar: number) {
  try { await save({ avatar }) }
  catch (caught) { toast(errorText(caught), 'error') }
}

async function changeFolder() {
  const downloads = await api.pickDownloads()
  if (downloads && saved.value) saved.value = { ...saved.value, downloads }
}

const interrupted = computed(() => transfers.value?.filter(({ state }) => state === 'Interrupted').length ?? 0)

const themes = [{ value: 'system', label: 'System' }, { value: 'light', label: 'Light' }, { value: 'dark', label: 'Dark' }] as const

const update = shallowRef<{ tone: 'positive' | 'info' | 'error'; text: string; isNew?: boolean }>()
async function checkUpdate() {
  update.value = undefined
  try {
    const { current, newest, isNew } = await api.checkUpdate()
    update.value = isNew ? { tone: 'info', text: `Version ${newest} is available. You have ${current}.`, isNew } : { tone: 'positive', text: `You have the newest version, ${current}.` }
  } catch (caught) {
    update.value = { tone: 'error', text: errorText(caught) }
    throw caught
  }
}
const pressed = (event: MouseEvent, work: () => Promise<unknown>) => press(event.currentTarget as HTMLElement, work)
</script>

<template>
  <section class="page" aria-label="Settings">
    <AlertBox v-if="loadError" tone="error">{{ loadError }}</AlertBox>
    <div class="grid wide">
      <form class="panel" :inert="!saved" @submit.prevent="saveName">
        <h2>This laptop</h2>
        <div class="field">
          <label for="own-name">Name</label>
          <div class="row">
            <input id="own-name" v-model="name" autocomplete="off" spellcheck="false" :aria-invalid="!!saved && !!nameError" aria-describedby="own-name-error" @input="saveError = ''">
            <button ref="saveButton" class="primary" type="submit" :disabled="!canSave" data-widest="Save...&#10;Failed">Save</button>
          </div>
          <p id="own-name-error" class="field-error" role="alert">{{ saveError || (saved ? nameError : '') }}</p>
        </div>
        <div class="field" role="group" aria-labelledby="own-colour">
          <span id="own-colour" class="label">Colour</span>
          <div class="chips">
            <button v-for="index in AVATARS" :key="index" class="avatar-chip" type="button" :aria-pressed="saved?.avatar === index - 1" :aria-label="`Colour ${index}`" @click="pickAvatar(index - 1)">
              <PersonAvatar :name="name" :avatar="index - 1" />
            </button>
          </div>
        </div>
        <p class="hint">Others see the name and colour from the next connection on.</p>
      </form>

      <section class="panel" aria-label="Downloads" :inert="!saved">
        <h2>Downloads</h2>
        <div class="field">
          <span class="label">Download folder</span>
          <p v-if="saved" class="path">{{ saved.downloads }}</p>
          <p v-else><span class="skeleton-value wide" /></p>
        </div>
        <div class="row wrap">
          <button class="secondary" type="button" @click="pressed($event, changeFolder)">Change</button>
          <button class="secondary" type="button" @click="pressed($event, api.openDownloads)">Open</button>
        </div>
        <div class="field">
          <span class="label">Interrupted downloads</span>
          <div class="row spread">
            <p>{{ interrupted ? `${interrupted} can be continued` : 'None' }}</p>
            <button class="secondary" type="button" :disabled="!interrupted" @click="pressed($event, api.clearInterrupted)">Clear</button>
          </div>
          <p class="hint">Clear also deletes their unfinished files.</p>
        </div>
      </section>

      <section class="panel" aria-label="App">
        <h2>App</h2>
        <div class="field" role="group" aria-labelledby="theme-label">
          <span id="theme-label" class="label">Theme</span>
          <div class="segmented themes">
            <button v-for="option in themes" :key="option.value" type="button" :aria-current="theme === option.value ? 'true' : undefined" @click="theme = option.value">{{ option.label }}</button>
          </div>
        </div>
        <div class="field">
          <span class="label">Version</span>
          <div class="row spread">
            <p class="number">{{ version }}</p>
            <button class="secondary" type="button" @click="pressed($event, checkUpdate)">Check for updates</button>
          </div>
          <p class="hint">Asks GitHub only when you press it. Nothing is downloaded.</p>
        </div>
        <AlertBox v-if="update" :tone="update.tone">
          {{ update.text }}
          <button v-if="update.isNew" class="secondary page-link" type="button" @click="pressed($event, api.openReleasePage)">Open download page</button>
        </AlertBox>
      </section>
    </div>
  </section>
</template>

<style scoped>
.row > input { flex: 1; }
.path { overflow-wrap: anywhere; }
.avatar-chip { display: grid; place-items: center; width: 52px; height: 52px; padding: 0; border-width: 2px; }
.avatar-chip[aria-pressed=true] { border-color: var(--accent); background: var(--accent-soft); }
.themes { background: var(--panel); }
.page-link { display: block; margin-block-start: 8px; }
</style>
