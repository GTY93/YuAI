<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { copyText } from '@/lib/clipboard'
import { renderMarkdown } from '@/lib/markdown'
import { state } from '@/stores/app'

const props = defineProps<{ content: string }>()
const emit = defineEmits<{ (e: 'link', url: string): void }>()

// 流式输出时按帧合并渲染，避免每个增量都重跑高亮
const displayed = ref(props.content)
let frame = 0

watch(
  () => props.content,
  (value) => {
    if (frame) cancelAnimationFrame(frame)
    frame = requestAnimationFrame(() => {
      displayed.value = value
      frame = 0
    })
  },
)

const html = computed(() =>
  renderMarkdown(displayed.value, { allowRemoteImages: state.settings.load_remote_images }),
)

async function onClick(event: MouseEvent) {
  const target = event.target as HTMLElement | null
  if (!target) return
  const copyButton = target.closest('[data-copy]') as HTMLButtonElement | null
  if (copyButton) {
    const block = copyButton.closest('.code-block')
    const code = block?.querySelector('code')?.textContent ?? ''
    const ok = await copyText(code)
    if (!ok) return
    copyButton.textContent = '已复制'
    copyButton.classList.add('copied')
    window.setTimeout(() => {
      copyButton.textContent = '复制'
      copyButton.classList.remove('copied')
    }, 1600)
    return
  }
  const anchor = target.closest('a[data-external]') as HTMLAnchorElement | null
  if (anchor) {
    event.preventDefault()
    const href = anchor.getAttribute('href') ?? ''
    if (/^(https?:|mailto:)/i.test(href)) emit('link', href)
  }
}
</script>

<template>
  <!-- html 来自 renderMarkdown：已禁用原始 HTML 并经 DOMPurify 清洗 -->
  <div class="md-body" v-html="html" @click="onClick" />
</template>
