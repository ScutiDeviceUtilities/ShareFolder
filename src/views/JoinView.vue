<script setup lang="ts">
import { onBeforeUnmount, ref, shallowRef, watch } from 'vue'
import type { Person, Session } from '../api/api'
import { useApi } from '../api/api'
import { errorText } from '../lib/format'
import RadarPanel from '../radar/RadarPanel.vue'
import { addressError } from '../session/address'
import WaitDialog from '../session/WaitDialog.vue'
import AlertBox from '../ui/AlertBox.vue'
import FieldDialog from '../ui/FieldDialog.vue'
import { press } from '../ui/usePress'

const HINT_AFTER_MS = 10_000

const props = defineProps<{ session: Extract<Session, { mode: 'looking' | 'waiting' }> }>()
const api = useApi()

// These stay while the session waits, so the radar behind the dialog does not start again.
const hosts = shallowRef<Person[]>([])
const publicNetwork = ref(false)
const reason = ref<string>()
const asked = shallowRef<Extract<Session, { mode: 'waiting' }>>()

const addressOpen = ref(false)
const hint = ref(false)
let timer: ReturnType<typeof setTimeout> | undefined

watch(() => props.session, (now, before) => {
  if (now.mode === 'waiting') {
    asked.value = now
    reason.value = undefined
    return
  }
  hosts.value = now.hosts
  publicNetwork.value = now.publicNetwork
  if (before?.mode !== 'looking' || now.reason !== before.reason) reason.value = now.reason
}, { immediate: true })

watch(() => props.session.mode === 'looking' && !hosts.value.length, (empty) => {
  clearTimeout(timer)
  hint.value = false
  if (empty) timer = setTimeout(() => { hint.value = true }, HINT_AFTER_MS)
}, { immediate: true })
onBeforeUnmount(() => clearTimeout(timer))

async function join(id: string) {
  reason.value = undefined
  try { await api.join(id) }
  catch (caught) { reason.value = errorText(caught) }
}
</script>

<template>
  <section class="page" aria-label="Join a host">
    <header class="head">
      <h2>Join a host</h2>
      <div class="row">
        <button class="secondary" type="button" @click="press($event.currentTarget as HTMLElement, api.stopLooking)">Back</button>
        <button class="secondary" type="button" @click="addressOpen = true">Connect by address</button>
      </div>
    </header>
    <AlertBox v-if="reason" tone="error" closable @close="reason = undefined">{{ reason }}</AlertBox>
    <AlertBox v-if="publicNetwork" tone="warning">
      This network is Public, so hosts may not appear here. Connect by address, or set the network to Private if you trust it.
      <button class="secondary network" type="button" @click="press($event.currentTarget as HTMLElement, api.openNetworkSettings)">Network settings</button>
    </AlertBox>
    <RadarPanel :people="hosts" label="Hosts" empty="Looking for hosts" @press="join">
      <p v-if="hint" class="small hint-text">No host yet. Both laptops must be on the same network. Some networks hide laptops from each other; then use <strong>Connect by address</strong>.</p>
    </RadarPanel>

    <WaitDialog v-if="asked" :open="session.mode === 'waiting'" :host="asked.host" :code="asked.code" :cancel="api.cancelJoin" />
    <FieldDialog v-model:open="addressOpen" title="Connect by address" label="Address of the host" action="Connect" value=""
      placeholder="192.168.1.10" :check="addressError" :work="(address) => api.joinAddress(address.trim())" />
  </section>
</template>

<style scoped>
.network { display: block; margin-block-start: 8px; }
.hint-text { color: var(--muted); font-size: 12px; font-weight: 400; }
</style>
