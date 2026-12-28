<script setup lang="ts">
import { computed } from 'vue'
import type { Transfer } from '../api/api'
import { useApi } from '../api/api'
import Icon from '../ui/Icon.vue'
import { press } from '../ui/usePress'
import { stateText } from './transfer-text'

/** `guest` is the name of the guest, on the host only. */
const props = defineProps<{ transfer: Transfer; guest?: string }>()
const api = useApi()

const open = computed(() => props.transfer.state === 'Running' || props.transfer.state === 'Waiting')
const bad = computed(() => props.transfer.state === 'Failed' || (props.transfer.state === 'Done' && props.transfer.failures.length > 0))
const direction = computed(() => props.transfer.direction === 'Download' ? 'Download' : 'Upload')

const actions = computed(() => {
  const { id, state, guest } = props.transfer
  if (guest !== undefined) return []
  if (open.value) return [{ label: 'Cancel', icon: 'close', work: () => api.cancelTransfer(id) }]
  if (state === 'Interrupted') return [
    { label: 'Continue', icon: 'play', work: () => api.resumeTransfer(id) },
    { label: 'Remove', icon: 'trash', work: () => api.cancelTransfer(id) },
  ]
  if (state === 'Failed' || state === 'Cancelled') return [{ label: 'Try again', icon: 'retry', work: () => api.retryTransfer(id) }]
  return []
})
</script>

<template>
  <li class="transfer">
    <span class="direction" :class="{ up: direction === 'Upload' }"><Icon name="download" /><span class="sr-only">{{ direction }}</span></span>
    <div class="row-text">
      <strong class="name">{{ transfer.name }}</strong>
      <span class="small number" :class="bad ? 'error' : 'muted'">{{ stateText(transfer) }}<template v-if="guest"> · <bdi>{{ guest }}</bdi></template></span>
    </div>
    <div class="row actions">
      <button v-for="action in actions" :key="action.label" class="icon-button" type="button" :title="action.label"
        :aria-label="`${action.label}: ${transfer.name}`" @click="press($event.currentTarget as HTMLElement, action.work)"><Icon :name="action.icon" /></button>
    </div>
    <progress v-if="open || transfer.state === 'Interrupted'" class="progress" :class="{ still: transfer.state !== 'Running' }"
      :aria-label="`Progress of ${transfer.name}`" :max="transfer.total || 1" :value="transfer.done" />
    <details v-if="transfer.failures.length" class="collapse">
      <summary class="small">{{ transfer.failures.length === 1 ? '1 item was not copied' : `${transfer.failures.length} items were not copied` }}</summary>
      <ul class="failures small">
        <li v-for="failure in transfer.failures" :key="failure.path"><bdi>{{ failure.path }}</bdi><span class="muted">{{ failure.error }}</span></li>
      </ul>
    </details>
  </li>
</template>

<style scoped>
.list-group > .transfer { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; gap: 6px 12px; min-height: 60px; }
.direction { display: grid; place-items: center; width: 36px; height: 36px; border-radius: 50%; background: var(--accent-soft); color: var(--accent); }
.up > .icon { rotate: 180deg; }
.name { overflow-wrap: anywhere; unicode-bidi: isolate; }
.actions { gap: 4px; }
.progress, details { grid-column: 1 / -1; }
.still { --progress-fill: var(--chart-bar); animation: none; }
.failures { display: grid; gap: 6px; margin: 0; padding: 0; list-style: none; }
.failures li { display: grid; gap: 1px; overflow-wrap: anywhere; }
</style>
