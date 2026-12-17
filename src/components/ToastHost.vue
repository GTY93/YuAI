<script setup lang="ts">
import { CircleAlert, CircleCheck, Info, X } from '@lucide/vue'
import { dismissToast, state } from '@/stores/app'
</script>

<template>
  <Teleport to="body">
    <div class="toast-host" aria-live="polite" aria-atomic="false">
      <TransitionGroup name="toast">
        <div v-for="item in state.toasts" :key="item.id" class="toast" :class="item.kind" role="status">
          <component
            :is="item.kind === 'success' ? CircleCheck : item.kind === 'error' ? CircleAlert : Info"
            :size="17"
            class="toast-icon"
          />
          <div class="toast-text">
            <strong>{{ item.text }}</strong>
            <span v-if="item.detail">{{ item.detail }}</span>
          </div>
          <button type="button" class="toast-close" aria-label="关闭提示" title="关闭" @click="dismissToast(item.id)">
            <X :size="14" />
          </button>
        </div>
      </TransitionGroup>
    </div>
  </Teleport>
</template>

<style scoped>
.toast-host {
  position: fixed;
  right: 18px;
  bottom: 18px;
  z-index: 4000;
  display: flex;
  flex-direction: column;
  gap: 8px;
  width: min(360px, calc(100vw - 36px));
  pointer-events: none;
}

.toast {
  display: flex;
  align-items: flex-start;
  gap: 9px;
  padding: 11px 10px 11px 13px;
  border-radius: 12px;
  border: 1px solid var(--border);
  background: var(--panel);
  box-shadow: var(--shadow);
  pointer-events: auto;
  font-size: 13.5px;
  line-height: 1.55;
}

.toast-icon {
  flex: none;
  margin-top: 2px;
  color: var(--text-2);
}

.toast.success .toast-icon {
  color: var(--accent);
}

.toast.error .toast-icon {
  color: var(--danger);
}

.toast-text {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.toast-text strong {
  font-weight: 600;
  color: var(--text);
  overflow-wrap: anywhere;
}

.toast-text span {
  font-size: 12.5px;
  color: var(--text-2);
  overflow-wrap: anywhere;
}

.toast-close {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  border-radius: 7px;
  color: var(--text-3);
  flex: none;
}

.toast-close:hover {
  background: var(--panel-hover);
  color: var(--text);
}

.toast-enter-active,
.toast-leave-active {
  transition: opacity 0.2s var(--ease), transform 0.2s var(--ease);
}

.toast-enter-from,
.toast-leave-to {
  opacity: 0;
  transform: translateY(8px);
}
</style>
