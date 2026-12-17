<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { resolveDialog, state } from '@/stores/app'

const card = ref<HTMLElement | null>(null)
const input = ref<HTMLInputElement | HTMLTextAreaElement | null>(null)
const promptValue = ref('')

watch(
  () => state.dialog,
  async (dialog) => {
    if (!dialog) return
    promptValue.value = dialog.value ?? ''
    await nextTick()
    if (dialog.mode === 'prompt') {
      input.value?.focus()
      if (input.value instanceof HTMLInputElement) input.value.select()
      return
    }
    const buttons = card.value?.querySelectorAll<HTMLElement>('button')
    if (!buttons?.length) return
    const danger = dialog.buttons?.some((b) => b.kind === 'danger')
    const target = danger ? buttons[buttons.length - 1] : buttons[0]
    target?.focus()
  },
  { immediate: true },
)

function cancel() {
  resolveDialog(null)
}

function submitPrompt() {
  resolveDialog(promptValue.value)
}

function onKeydown(event: KeyboardEvent) {
  const dialog = state.dialog
  if (!dialog) return
  if (event.key === 'Escape') {
    event.preventDefault()
    event.stopPropagation()
    cancel()
    return
  }
  if (dialog.mode === 'prompt' && event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
    const target = event.target as HTMLElement
    if (target.tagName === 'TEXTAREA') return
    event.preventDefault()
    submitPrompt()
    return
  }
  if (event.key === 'Tab') {
    const focusable = card.value?.querySelectorAll<HTMLElement>(
      'button:not([disabled]), input:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
    )
    if (!focusable?.length) return
    const first = focusable[0]
    const last = focusable[focusable.length - 1]
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault()
      last.focus()
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault()
      first.focus()
    }
  }
}

function onGlobalKey(event: KeyboardEvent) {
  if (state.dialog) onKeydown(event)
}

onMounted(() => document.addEventListener('keydown', onGlobalKey, true))
onBeforeUnmount(() => document.removeEventListener('keydown', onGlobalKey, true))
</script>

<template>
  <Teleport to="body">
    <div v-if="state.dialog" class="overlay" @click.self="cancel">
      <div ref="card" class="card" role="dialog" aria-modal="true" :aria-label="state.dialog.title">
        <h2>{{ state.dialog.title }}</h2>
        <p v-if="state.dialog.body" class="body">{{ state.dialog.body }}</p>
        <p v-if="state.dialog.detail" class="detail">{{ state.dialog.detail }}</p>

        <template v-if="state.dialog.mode === 'prompt'">
          <label class="prompt-field">
            <span v-if="state.dialog.label" class="prompt-label">{{ state.dialog.label }}</span>
            <textarea
              v-if="state.dialog.multiline"
              ref="input"
              v-model="promptValue"
              class="textarea"
              rows="5"
              :placeholder="state.dialog.placeholder"
              @keydown.esc.stop="cancel"
            />
            <input
              v-else
              ref="input"
              v-model="promptValue"
              class="input"
              type="text"
              :placeholder="state.dialog.placeholder"
              @keydown.esc.stop="cancel"
            />
          </label>
        </template>

        <div class="actions">
          <template v-if="state.dialog.mode === 'prompt'">
            <button type="button" class="btn ghost" @click="cancel">取消</button>
            <button type="button" class="btn primary" @click="submitPrompt">{{ state.dialog.confirmLabel || '保存' }}</button>
          </template>
          <template v-else>
            <button
              v-for="button in state.dialog.buttons"
              :key="button.value"
              type="button"
              class="btn"
              :class="button.kind ?? 'ghost'"
              @click="resolveDialog(button.value)"
            >
              {{ button.label }}
            </button>
          </template>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.overlay {
  position: fixed;
  inset: 0;
  z-index: 3000;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
  background: var(--overlay);
  animation: fade-in 0.14s var(--ease);
}

.card {
  width: min(480px, 100%);
  padding: 24px 24px 20px;
  border-radius: 18px;
  border: 1px solid var(--border);
  background: var(--panel);
  box-shadow: var(--shadow);
  animation: rise-in 0.18s var(--ease);
}

.card h2 {
  font-size: 17px;
  font-weight: 650;
  line-height: 1.5;
}

.body {
  margin-top: 10px;
  font-size: 14px;
  line-height: 1.7;
  color: var(--text-2);
  overflow-wrap: anywhere;
}

.detail {
  margin-top: 8px;
  padding: 9px 12px;
  border-radius: 10px;
  background: var(--panel-2);
  font-size: 13px;
  line-height: 1.65;
  color: var(--text-2);
  overflow-wrap: anywhere;
}

.prompt-field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin-top: 14px;
}

.prompt-label {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-2);
}

.actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 20px;
  flex-wrap: wrap;
}
</style>
