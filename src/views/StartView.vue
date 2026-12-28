<script setup lang="ts">
import { ref, watch } from 'vue'
import type { Picked, Session } from '../api/api'
import { useApi } from '../api/api'
import { errorText } from '../lib/format'
import AlertBox from '../ui/AlertBox.vue'
import ConfirmDialog from '../ui/ConfirmDialog.vue'
import Icon from '../ui/Icon.vue'
import { press, pressOnly } from '../ui/usePress'

const props = defineProps<{ session: Extract<Session, { mode: 'idle' }> }>()
const api = useApi()

const reason = ref<string>()
watch(() => props.session, ({ reason: next }) => { reason.value = next }, { immediate: true })

const busy = ref<'host' | 'join'>()
const error = ref('')
const picked = ref<Picked>()
const warningOpen = ref(false)

async function run(kind: 'host' | 'join', event: MouseEvent, work: () => Promise<void>) {
  if (busy.value) return
  pressOnly(event.currentTarget as HTMLElement)
  busy.value = kind
  error.value = ''
  try { await work() }
  catch (caught) { error.value = errorText(caught) }
  finally { busy.value = undefined }
}

async function host() {
  const next = await api.pickFolder()
  if (!next) return
  picked.value = next
  if (next.warning) warningOpen.value = true
  else await api.startHosting()
}

/** Its error needs the button to the network settings, so it stands in the page. */
async function hostAnyway() {
  error.value = ''
  try { await api.startHosting() }
  catch (caught) { error.value = errorText(caught) }
}

const cards = [
  { kind: 'host', icon: 'share', title: 'Host a connection', text: 'Choose a folder and decide who may open it.', work: host },
  { kind: 'join', icon: 'search', title: 'Join a host', text: 'Find a laptop that shares a folder on this network.', work: api.startLooking },
] as const
</script>

<template>
  <section class="page start" aria-label="Share">
    <AlertBox v-if="reason" tone="warning" closable @close="reason = undefined">{{ reason }}</AlertBox>
    <AlertBox v-if="error" tone="error" title="Sharing did not start" closable @close="error = ''">
      {{ error }}
      <button class="secondary network" type="button" @click="press($event.currentTarget as HTMLElement, api.openNetworkSettings)">Network settings</button>
    </AlertBox>
    <div class="cards">
      <button v-for="card in cards" :key="card.kind" class="card" type="button" :aria-busy="busy === card.kind" @click="run(card.kind, $event, card.work)">
        <span class="card-icon"><span v-if="busy === card.kind" class="spinner" /><Icon v-else :name="card.icon" /></span>
        <strong>{{ card.title }}</strong>
        <span class="muted">{{ card.text }}</span>
      </button>
    </div>
    <ConfirmDialog v-model:open="warningOpen" title="Share this folder?" action="Share anyway" :work="hostAnyway">
      {{ picked?.warning }}
      <bdi class="folder">{{ picked?.folder }}</bdi>
    </ConfirmDialog>
  </section>
</template>

<style scoped>
.start { grid-template-rows: auto; }
.cards { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--gap); }
.card { display: grid; align-content: center; justify-items: center; gap: 6px; min-width: 0; min-height: min(340px, 60vh); padding: 24px; background: var(--surface); text-align: center; }
.card strong { font-size: 18px; }
.card-icon { display: grid; place-items: center; width: 72px; height: 72px; margin-block-end: 10px; border-radius: 50%; background: var(--accent-soft); color: var(--accent); }
.card-icon .icon { width: 32px; height: 32px; }
.card-icon .spinner { width: 28px; height: 28px; }
.network { display: block; margin-block-start: 8px; }
.folder { display: block; margin-block-start: 8px; font-weight: 600; overflow-wrap: anywhere; }
@media (max-width: 767px) {
  .cards { grid-template-columns: minmax(0, 1fr); }
  .card { min-height: 200px; }
}
</style>
