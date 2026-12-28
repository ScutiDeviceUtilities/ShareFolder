<script setup lang="ts">
import { useId } from 'vue'
import type { Person } from '../api/api'
import AppDialog from '../ui/AppDialog.vue'
import { press } from '../ui/usePress'
import CodeDigits from './CodeDigits.vue'

defineProps<{ open: boolean; host: Person; code?: string; cancel: () => Promise<void> }>()
const titleId = useId()
</script>

<template>
  <AppDialog :open="open" :labelledby="titleId" :dismissible="false">
    <h2 :id="titleId" class="title">Waiting for <bdi>{{ host.name }}</bdi></h2>
    <CodeDigits v-if="code" :code="code" />
    <div v-else class="skeleton no-code" role="status" aria-label="Connecting" />
    <p class="same">The host must see the same code. If the codes differ, someone is between the laptops: cancel.</p>
    <div class="dialog-actions">
      <button class="secondary" type="button" autofocus @click="press($event.currentTarget as HTMLElement, cancel, { done: 'Cancel' })">Cancel</button>
    </div>
  </AppDialog>
</template>

<style scoped>
.title { overflow-wrap: anywhere; }
.no-code { height: 80px; }
.same { margin-block-start: 12px; }
</style>
