<script setup lang="ts">
import { MoreHorizontal } from '@lucide/vue'
import { nextTick, onBeforeUnmount, ref } from 'vue'

export interface MenuItem {
  label?: string
  danger?: boolean
  disabled?: boolean
  divider?: boolean
  action?: () => void
}

const props = withDefaults(defineProps<{ items: MenuItem[]; align?: 'left' | 'right'; label?: string }>(), {
  align: 'right',
  label: '更多操作',
})

const open = ref(false)
const trigger = ref<HTMLElement | null>(null)
const menu = ref<HTMLElement | null>(null)
const position = ref({ top: 0, left: 0 })

function detach() {
  document.removeEventListener('pointerdown', onDocPointer, true)
  document.removeEventListener('keydown', onKey, true)
  window.removeEventListener('resize', close)
  window.removeEventListener('scroll', close, true)
}

function close() {
  open.value = false
  detach()
}

function onDocPointer(event: PointerEvent) {
  const target = event.target as Node
  if (menu.value?.contains(target) || trigger.value?.contains(target)) return
  close()
}

function onKey(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    event.stopPropagation()
    close()
    trigger.value?.focus()
  }
}

function place() {
  const rect = trigger.value?.getBoundingClientRect()
  const el = menu.value
  if (!rect || !el) return
  const width = el.offsetWidth
  const height = el.offsetHeight
  let left = props.align === 'right' ? rect.right - width : rect.left
  left = Math.max(8, Math.min(left, window.innerWidth - width - 8))
  let top = rect.bottom + 6
  if (top + height > window.innerHeight - 8) {
    top = Math.max(8, rect.top - height - 6)
  }
  position.value = { top, left }
}

async function toggle() {
  if (open.value) {
    close()
    return
  }
  open.value = true
  await nextTick()
  place()
  document.addEventListener('pointerdown', onDocPointer, true)
  document.addEventListener('keydown', onKey, true)
  window.addEventListener('resize', close)
  window.addEventListener('scroll', close, true)
}

function run(item: MenuItem) {
  if (item.disabled) return
  close()
  item.action?.()
}

onBeforeUnmount(detach)
</script>

<template>
  <span class="action-menu">
    <button
      ref="trigger"
      type="button"
      class="icon-btn"
      :class="{ active: open }"
      :aria-label="label"
      :title="label"
      aria-haspopup="menu"
      :aria-expanded="open"
      @click.stop="toggle"
    >
      <slot name="trigger"><MoreHorizontal :size="18" /></slot>
    </button>
    <Teleport to="body">
      <div
        v-if="open"
        ref="menu"
        class="menu-pop"
        role="menu"
        :style="{ top: `${position.top}px`, left: `${position.left}px` }"
        @click.stop
      >
        <template v-for="(item, index) in items" :key="index">
          <div v-if="item.divider" class="menu-divider" />
          <button
            v-else
            type="button"
            class="menu-item"
            :class="{ danger: item.danger }"
            :disabled="item.disabled"
            role="menuitem"
            @click.stop="run(item)"
          >
            {{ item.label }}
          </button>
        </template>
      </div>
    </Teleport>
  </span>
</template>

<style scoped>
.action-menu {
  display: inline-flex;
}
</style>
