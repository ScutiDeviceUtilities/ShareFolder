<script setup lang="ts">
/** The same code stands on both laptops, so people can compare it. */
defineProps<{ code: string }>()
</script>

<template>
  <p class="code number" role="group" :aria-label="`Code ${[...code.replaceAll(' ', '')].join(' ')}`"><span aria-hidden="true">{{ code }}</span></p>
</template>

<style scoped>
.code { margin: 0; padding: 16px; border-radius: var(--radius); background: var(--accent-soft); color: var(--accent); font-size: 40px; font-weight: 700; line-height: 1.2; text-align: center; letter-spacing: 4px; }
</style>
