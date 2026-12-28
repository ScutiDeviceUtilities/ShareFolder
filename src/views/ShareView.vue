<script setup lang="ts">
import { useSession } from '../session/useSession'
import AlertBox from '../ui/AlertBox.vue'
import FilesView from './FilesView.vue'
import HostView from './HostView.vue'
import JoinView from './JoinView.vue'
import StartView from './StartView.vue'

const { session, error } = useSession()
</script>

<template>
  <StartView v-if="session?.mode === 'idle'" :session="session" />
  <HostView v-else-if="session?.mode === 'hosting'" :session="session" />
  <JoinView v-else-if="session?.mode === 'looking' || session?.mode === 'waiting'" :session="session" />
  <FilesView v-else-if="session?.mode === 'joined'" :session="session" />
  <section v-else class="page" aria-label="Share">
    <AlertBox v-if="error" tone="error">{{ error }}</AlertBox>
    <div v-else class="grid wide" role="status" aria-label="Loading">
      <div class="skeleton loading-card" /><div class="skeleton loading-card" />
    </div>
  </section>
</template>

<style scoped>
.loading-card { height: 220px; }
</style>
