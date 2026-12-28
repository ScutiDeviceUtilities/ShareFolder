<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from 'vue'
import { useApi } from '../api/api'
import ConfirmDialog from '../ui/ConfirmDialog.vue'
import { useSession } from './useSession'

const api = useApi()
const { session } = useSession()
const open = ref(false)
onBeforeUnmount(api.onCloseAsked(() => { open.value = true }))

const stops = computed(() => {
  const now = session.value
  if (now?.mode === 'hosting' && now.guests.length) return `${now.guests.length === 1 ? '1 guest is' : `${now.guests.length} guests are`} disconnected, and running transfers stop.`
  if (now?.mode === 'joined') return `The connection to ${now.host.name} ends, and running transfers stop.`
  return 'Running transfers stop.'
})
</script>

<template>
  <ConfirmDialog v-model:open="open" title="Close ShareFolder?" action="Close" :work="api.quit">{{ stops }}</ConfirmDialog>
</template>
