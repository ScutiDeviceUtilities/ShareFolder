<script setup lang="ts">
import { computed } from 'vue'
import { useApi } from '../api/api'
import { useSession } from '../session/useSession'
import { useTransfers } from '../session/useTransfers'
import TransferRow from '../transfers/TransferRow.vue'
import { sorted } from '../transfers/transfer-text'
import AlertBox from '../ui/AlertBox.vue'
import { press } from '../ui/usePress'

const api = useApi()
const { session } = useSession()
const { transfers, error } = useTransfers()
const rows = computed(() => sorted(transfers.value ?? []))
const running = computed(() => rows.value.filter(({ state }) => state === 'Running' || state === 'Waiting').length)

const names = computed(() => new Map(session.value?.mode === 'hosting' ? session.value.guests.map(({ id, name }) => [id, name]) : []))
const guestName = (id?: string) => id === undefined ? undefined : names.value.get(id) ?? 'A guest who left'
</script>

<template>
  <section class="page" aria-label="Transfers">
    <header class="head">
      <h2>{{ running ? `${running} running or waiting` : 'Transfers' }}</h2>
      <button class="secondary" type="button" @click="press($event.currentTarget as HTMLElement, api.openDownloads)">Open download folder</button>
    </header>
    <AlertBox v-if="error" tone="error">{{ error }}</AlertBox>
    <div v-else-if="!transfers" class="skeleton loading-list" role="status" aria-label="Loading" />
    <ul v-else-if="rows.length" class="list-group" aria-label="Transfers">
      <TransferRow v-for="row in rows" :key="row.id" :transfer="row" :guest="guestName(row.guest)" />
    </ul>
    <p v-else class="muted">Downloads and uploads show here while they run and after they end.</p>
  </section>
</template>

<style scoped>
.loading-list { height: 180px; }
</style>
