<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted } from 'vue'
import AppHeader from '@/components/AppHeader.vue'
import AppSidebar from '@/components/AppSidebar.vue'
import ChatView from '@/components/ChatView.vue'
import Composer from '@/components/Composer.vue'
import ConfirmDialog from '@/components/ConfirmDialog.vue'
import SettingsDialog from '@/components/SettingsDialog.vue'
import ToastHost from '@/components/ToastHost.vue'
import UsageDialog from '@/components/UsageDialog.vue'
import { activeMessages, bootstrap, closeSettings, newConversation, state } from '@/stores/app'

function onKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    if (state.dialog) return
    if (state.usageOpen) {
      state.usageOpen = false
      return
    }
    if (state.sidebarDrawerOpen) {
      state.sidebarDrawerOpen = false
      return
    }
    return
  }
  const mod = event.ctrlKey || event.metaKey
  if (!mod || event.altKey || event.shiftKey) return
  const key = event.key.toLowerCase()
  if (key === 'k') {
    event.preventDefault()
    if (state.settingsOpen) closeSettings()
    if (state.usageOpen) state.usageOpen = false
    void nextTick(() => window.dispatchEvent(new Event('yuai:focus-search')))
    return
  }
  if (key === 'n') {
    event.preventDefault()
    if (state.settingsOpen) closeSettings()
    if (state.usageOpen) state.usageOpen = false
    void newConversation()
  }
}

onMounted(() => {
  document.addEventListener('keydown', onKeydown)
  void bootstrap()
})

onBeforeUnmount(() => document.removeEventListener('keydown', onKeydown))
</script>

<template>
  <div
    class="app"
    :class="{
      'sidebar-collapsed': state.sidebarCollapsed,
      narrow: state.narrow,
      'drawer-open': state.sidebarDrawerOpen,
    }"
  >
    <div class="sidebar-slot">
      <AppSidebar />
    </div>
    <div v-if="state.narrow && state.sidebarDrawerOpen" class="scrim" @click="state.sidebarDrawerOpen = false" />

    <main class="main" :class="{welcome:state.providers.length && !activeMessages.length}">
      <AppHeader />
      <div v-if="state.bootError" class="boot-error" role="alert">
        <strong>无法读取本地数据</strong>
        <p>{{ state.bootError }}</p>
        <button type="button" class="btn primary small" @click="bootstrap">重试</button>
      </div>
      <template v-else>
        <ChatView />
        <Composer v-if="state.providers.length" />
      </template>
    </main>

    <SettingsDialog v-if="state.settingsOpen" />
    <UsageDialog v-if="state.usageOpen" />
    <ConfirmDialog />
    <ToastHost />
  </div>
</template>

<style scoped>
.app {
  position: relative;
  display: flex;
  width: 100%;
  height: 100%;
  overflow: hidden;
  background: var(--bg);
}

.sidebar-slot {
  flex: none;
  width: var(--sidebar-width);
  height: 100%;
  transition: margin-left 0.22s var(--ease), opacity 0.18s var(--ease);
}

.app.sidebar-collapsed .sidebar-slot {
  margin-left: calc(-1 * var(--sidebar-width));
  opacity: 0;
  pointer-events: none;
}

.app.narrow .sidebar-slot {
  position: fixed;
  top: 0;
  bottom: 0;
  left: 0;
  z-index: 1200;
  margin-left: 0;
  opacity: 1;
  transform: translateX(-102%);
  transition: transform 0.22s var(--ease);
  box-shadow: var(--shadow);
}

.app.narrow.drawer-open .sidebar-slot {
  transform: translateX(0);
}

.scrim {
  position: fixed;
  inset: 0;
  z-index: 1100;
  background: var(--overlay);
  animation: fade-in 0.16s var(--ease);
}

.main {
  flex: 1;
  min-width: 0;
  height: 100%;
  display: flex;
  flex-direction: column;
}

.boot-error {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  padding: 32px;
  text-align: center;
}

.boot-error strong {
  font-size: 17px;
  color: var(--danger);
}

.boot-error p {
  max-width: 460px;
  font-size: 13.5px;
  line-height: 1.7;
  color: var(--text-2);
  overflow-wrap: anywhere;
}
</style>
