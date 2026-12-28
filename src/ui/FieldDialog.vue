<script setup lang="ts">
import { computed, nextTick, ref, useId, watch } from 'vue'
import { errorText } from '../lib/format'
import AppDialog from './AppDialog.vue'
import { press } from './usePress'

const props = defineProps<{
  open: boolean
  title: string
  label: string
  action: string
  value: string
  placeholder?: string
  /** The error text for a value, empty when it is good. */
  check: (value: string) => string
  work: (value: string) => Promise<void>
}>()
const emit = defineEmits<{ 'update:open': [open: boolean] }>()

const titleId = useId()
const fieldId = useId()
const errorId = useId()
const input = ref<HTMLInputElement>()
const button = ref<HTMLButtonElement>()
const name = ref('')
const touched = ref(false)
const workError = ref('')
const busy = ref(false)
const fieldError = computed(() => workError.value || (touched.value ? props.check(name.value) : ''))
let opening = 0

watch(() => props.open, async isOpen => {
  const current = ++opening
  if (!isOpen) return
  name.value = props.value
  touched.value = false
  workError.value = ''
  await nextTick()
  if (!props.open || current !== opening || !input.value) return
  const dot = name.value.lastIndexOf('.')
  input.value.focus()
  input.value.setSelectionRange(0, dot < 1 ? name.value.length : dot)
}, { immediate: true })

function edited() {
  touched.value = true
  workError.value = ''
}

async function submit() {
  if (busy.value || !button.value) return
  touched.value = true
  workError.value = ''
  if (props.check(name.value)) {
    input.value?.focus()
    return
  }
  const current = opening
  const submitted = name.value
  busy.value = true
  try {
    await press(button.value, async () => {
      try {
        await props.work(submitted)
        if (props.open && current === opening) emit('update:open', false)
      } catch (caught) {
        if (props.open && current === opening) {
          workError.value = (typeof caught === 'string' ? caught : errorText(caught)) || 'Something went wrong.'
        }
        throw caught
      }
    }, { lazy: true })
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <AppDialog :open="open" :labelledby="titleId" :dismissible="!busy" @update:open="emit('update:open', $event)">
    <form @submit.prevent="submit">
      <h2 :id="titleId">{{ title }}</h2>
      <div class="field">
        <label :for="fieldId">{{ label }}</label>
        <input :id="fieldId" ref="input" v-model="name" type="text" :placeholder="placeholder" autocomplete="off" spellcheck="false" autofocus
          :disabled="busy" :aria-invalid="fieldError ? 'true' : undefined" :aria-describedby="errorId"
          @input="edited" @blur="touched = true">
        <p :id="errorId" class="field-error" role="alert">{{ fieldError }}</p>
      </div>
      <div class="dialog-actions">
        <button class="secondary" type="button" data-close :disabled="busy" @click="emit('update:open', false)">Cancel</button>
        <button ref="button" class="primary" type="submit" :disabled="busy" :data-widest="`${action}...\nFailed`">{{ action }}</button>
      </div>
    </form>
  </AppDialog>
</template>
