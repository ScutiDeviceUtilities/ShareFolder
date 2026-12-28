<script setup lang="ts">
import AppShell from './shell/AppShell.vue'
import ToastHost from './ui/ToastHost.vue'
import CloseDialog from './session/CloseDialog.vue'
</script>

<template>
  <AppShell><RouterView /></AppShell>
  <CloseDialog />
  <ToastHost />
</template>
