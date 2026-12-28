<script setup lang="ts">
import { computed, ref, shallowRef, watch } from 'vue'
import type { Access, JoinRequest, Session } from '../api/api'
import { useApi } from '../api/api'
import RadarPanel from '../radar/RadarPanel.vue'
import GuestRow from '../session/GuestRow.vue'
import RequestDialog from '../session/RequestDialog.vue'
import ConfirmDialog from '../ui/ConfirmDialog.vue'
import InputGroup from '../ui/InputGroup.vue'
import { toast } from '../ui/toast'
import { press } from '../ui/usePress'

const props = defineProps<{ session: Extract<Session, { mode: 'hosting' }> }>()
const api = useApi()

const opened = shallowRef<JoinRequest>()
const requestOpen = ref(false)
const answered = ref(false)
const waiting = computed(() => props.session.requests.some(({ id }) => id === opened.value?.id))
watch(waiting, (now) => {
  if (now || !requestOpen.value) return
  requestOpen.value = false
  if (!answered.value) toast(`${opened.value?.name} is no longer waiting.`)
}, { flush: 'sync' })

function open(id: string) {
  opened.value = props.session.requests.find((request) => request.id === id)
  answered.value = false
  requestOpen.value = !!opened.value
}

async function answer(access: Access | null) {
  if (!opened.value) return
  answered.value = true
  try { await api.answer(opened.value.id, access) }
  catch (caught) {
    answered.value = false
    throw caught
  }
}

const stopping = ref(false)
function stop(event: MouseEvent) {
  if (props.session.guests.length) stopping.value = true
  else void press(event.currentTarget as HTMLElement, api.stopHosting)
}
</script>

<template>
  <section class="page" aria-label="Hosting">
    <header class="head">
      <div class="folder">
        <p class="small muted">Sharing</p>
        <h2>{{ session.folder }}</h2>
      </div>
      <button class="secondary error" type="button" @click="stop">Stop hosting</button>
    </header>

    <div class="sides">
      <RadarPanel :people="session.requests" label="Requests" empty="Waiting for requests" @press="open">
        <p class="small how">On the other laptop, open ShareFolder and press <strong>Join a host</strong>.</p>
      </RadarPanel>
      <div class="side">
        <section class="panel" aria-label="Connected">
          <h3>Connected</h3>
          <ul v-if="session.guests.length" class="list-group">
            <GuestRow v-for="guest in session.guests" :key="guest.id" :guest="guest" />
          </ul>
          <p v-else class="muted">Nobody yet. Press a laptop on the radar to let it in.</p>
        </section>
        <section class="panel" aria-label="Address">
          <h3>Address of this laptop</h3>
          <InputGroup v-for="address in session.addresses" :key="address" :model-value="address" action="copy" readonly aria-label="Address of this laptop" />
          <p class="hint">Only needed when the other laptop does not find this one.</p>
        </section>
      </div>
    </div>

    <RequestDialog v-if="opened" v-model:open="requestOpen" :request="opened" :answer="answer" />
    <ConfirmDialog v-model:open="stopping" title="Stop hosting?" action="Stop hosting" :work="api.stopHosting">
      Everyone is disconnected, and running transfers stop.
    </ConfirmDialog>
  </section>
</template>

<style scoped>
.folder { overflow-wrap: anywhere; }
.folder h2 { font-size: 18px; unicode-bidi: isolate; }
.sides { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: var(--gap); align-items: start; }
.side { display: grid; gap: var(--gap); min-width: 0; }
.how { color: var(--muted); font-size: 12px; font-weight: 400; }
@media (max-width: 900px) { .sides { grid-template-columns: minmax(0, 1fr); } }
</style>
