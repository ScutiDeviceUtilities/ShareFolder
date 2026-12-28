<script setup lang="ts">
import UserAvatar from '../ui/UserAvatar.vue'

/** `avatar` picks one of 8 colours. */
defineProps<{ name: string; avatar: number }>()
</script>

<template>
  <UserAvatar class="person-tint" :name="name" :data-avatar="avatar" />
</template>

<style scoped>
.person-tint { --avatar-tint: var(--chart-1); background: color-mix(in srgb, var(--avatar-tint) 36%, var(--panel)); color: var(--text); }
.person-tint[data-avatar='1'] { --avatar-tint: var(--chart-2); }
.person-tint[data-avatar='2'] { --avatar-tint: var(--chart-3); }
.person-tint[data-avatar='3'] { --avatar-tint: var(--chart-4); }
.person-tint[data-avatar='4'] { --avatar-tint: var(--chart-5); }
.person-tint[data-avatar='5'] { --avatar-tint: var(--chart-6); }
.person-tint[data-avatar='6'] { --avatar-tint: color-mix(in oklab, var(--accent) 60%, var(--chart-5)); }
.person-tint[data-avatar='7'] { --avatar-tint: color-mix(in oklab, var(--chart-bad) 80%, var(--error)); }
</style>
