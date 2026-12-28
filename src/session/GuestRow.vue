<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import type { Access, Guest } from '../api/api'
import { useApi } from '../api/api'
import { errorText } from '../lib/format'
import ConfirmDialog from '../ui/ConfirmDialog.vue'
import Icon from '../ui/Icon.vue'
import SelectMenu from '../ui/SelectMenu.vue'
import { toast } from '../ui/toast'
import { vTip } from '../ui/tooltip'
import PersonAvatar from './PersonAvatar.vue'
import { useTransfers } from './useTransfers'

const props = defineProps<{ guest: Guest }>()
const api = useApi()
const { transfers } = useTransfers()

const options: { value: Access; label: string }[] = [{ value: 'ViewOnly', label: 'View only' }, { value: 'Full', label: 'Full access' }]
const pending = ref<Access>()
watch(() => props.guest.access, () => { pending.value = undefined })
const asking = ref(false)

const running = computed(() => {
  const now = transfers.value?.find(({ guest, state }) => guest === props.guest.id && state === 'Running')
  if (!now) return undefined
  const percent = now.total ? Math.floor(now.done / now.total * 100) : 0
  return `${now.direction === 'Download' ? 'Downloads' : 'Uploads'} ${now.name} (${percent}%)`
})

async function setAccess(value: string) {
  pending.value = value as Access
  try { await api.setAccess(props.guest.id, pending.value) }
  catch (caught) {
    pending.value = undefined
    toast(errorText(caught), 'error')
  }
}
</script>

<template>
  <li>
    <div class="guest">
      <PersonAvatar :name="guest.name" :avatar="guest.avatar" />
      <div class="row-text">
        <strong v-tip="guest.name" class="cut" dir="auto">{{ guest.name }}</strong>
        <span v-if="running" v-tip="running" class="cut small muted">{{ running }}</span>
        <span v-else class="small muted number">{{ guest.address }}</span>
      </div>
      <SelectMenu :label="`Access of ${guest.name}`" :options="options" :value="pending ?? guest.access" :disabled="!!pending" @update:value="setAccess" />
      <button class="icon-button error" type="button" :aria-label="`Disconnect ${guest.name}`" title="Disconnect" @click="asking = true"><Icon name="close" /></button>
    </div>
    <ConfirmDialog v-model:open="asking" title="Disconnect this guest?" action="Disconnect" :work="() => api.disconnect(guest.id)">
      <bdi>{{ guest.name }}</bdi> loses access at once, and a running transfer stops.
    </ConfirmDialog>
  </li>
</template>

<style scoped>
.guest { display: flex; align-items: center; gap: 10px; flex: 1; min-width: 0; }
.guest > :not(.row-text) { flex: none; }
.cut { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
