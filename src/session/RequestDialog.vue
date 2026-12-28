<script setup lang="ts">
import { ref, useId, watch } from 'vue'
import type { Access, JoinRequest } from '../api/api'
import { errorText } from '../lib/format'
import AppDialog from '../ui/AppDialog.vue'
import { press } from '../ui/usePress'
import CodeDigits from './CodeDigits.vue'
import PersonAvatar from './PersonAvatar.vue'

const props = defineProps<{ open: boolean; request: JoinRequest; answer: (access: Access | null) => Promise<void> }>()
const emit = defineEmits<{ 'update:open': [open: boolean] }>()

const titleId = useId()
const access = ref<Access>('ViewOnly')
const busy = ref(false)
const error = ref('')
watch(() => [props.open, props.request.id], () => {
  access.value = 'ViewOnly'
  error.value = ''
})

const choices: { value: Access; title: string; text: string }[] = [
  { value: 'ViewOnly', title: 'View only', text: 'Look at and download files.' },
  { value: 'Full', title: 'Full access', text: 'Also upload, rename, move and delete.' },
]

async function send(event: MouseEvent, choice: Access | null) {
  if (busy.value) return
  busy.value = true
  error.value = ''
  await press(event.currentTarget as HTMLElement, async () => {
    try { await props.answer(choice) }
    catch (caught) {
      error.value = errorText(caught)
      throw caught
    }
  }, { lazy: true })
  busy.value = false
}
</script>

<template>
  <AppDialog :open="open" :labelledby="titleId" :dismissible="!busy" @update:open="emit('update:open', $event)">
    <header class="row who">
      <PersonAvatar :name="request.name" :avatar="request.avatar" />
      <div class="row-text">
        <h2 :id="titleId"><bdi>{{ request.name }}</bdi> wants to join</h2>
        <p class="muted small number">{{ request.address }}</p>
      </div>
    </header>
    <CodeDigits :code="request.code" />
    <p class="same">Check that the other laptop shows the same code. If not, someone is between the laptops: decline.</p>
    <fieldset class="choice-cards" :disabled="busy">
      <legend>Access</legend>
      <label v-for="choice in choices" :key="choice.value" class="choice-card">
        <input v-model="access" type="radio" name="access" :value="choice.value">
        <strong>{{ choice.title }}</strong>
        <span class="muted small">{{ choice.text }}</span>
      </label>
    </fieldset>
    <p class="field-error" role="alert">{{ error }}</p>
    <div class="dialog-actions">
      <button class="secondary error" type="button" data-decline data-widest="Decline...&#10;Failed" @click="send($event, null)">Decline</button>
      <button class="primary" type="button" autofocus data-widest="Accept...&#10;Failed" @click="send($event, access)">Accept</button>
    </div>
  </AppDialog>
</template>

<style scoped>
.who { margin-block-end: 12px; }
.who h2 { margin: 0; overflow-wrap: anywhere; }
.same { margin-block: 12px; }
.choice-cards { grid-template-columns: repeat(auto-fit, minmax(min(100%, 180px), 1fr)); }
.choice-card:not(:has(input:checked)) { background: var(--surface); }
.dialog-actions { margin-block-start: 4px; }
</style>
