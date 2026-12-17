<script setup lang="ts">
import { ArrowDown } from '@lucide/vue'
import { computed, nextTick, ref, watch } from 'vue'
import brandMark from '@/assets/brand/yuai-mark.png'
import MessageItem from '@/components/MessageItem.vue'
import {
  activeMessages,
  activeModel,
  generatingActive,
  modelLabel,
  openSettings,
  queueDraft,
  state,
} from '@/stores/app'

const scroller = ref<HTMLElement | null>(null)
const atBottom = ref(true)
const unread = ref(false)

const starters = [
  { label: '解释代码', desc: '粘贴片段，逐段讲清楚', text: '请逐段解释下面这段代码的作用、关键实现和潜在问题，并给出改进建议：\n\n```\n\n```' },
  { label: '润色文字', desc: '更清晰、更专业', text: '请帮我把下面这段文字润色得更清晰、更专业，保持原意与语气：\n\n' },
  { label: '翻译成英文', desc: '保留格式，表达自然', text: '请把下面这段内容翻译成自然地道的英文，并保留原有格式：\n\n' },
]

const hasProviders = computed(() => state.providers.length > 0)
const showGreeting = computed(() => hasProviders.value && activeMessages.value.length === 0)
const lastVersion = computed(() => {
  const list = activeMessages.value
  if (!list.length) return null
  const message = list[list.length - 1]
  return message.versions.find((v) => v.id === message.active_version_id) ?? message.versions[message.versions.length - 1] ?? null
})

const contentTick = computed(() => {
  const list = activeMessages.value
  const last = list[list.length - 1]
  return `${list.length}|${last?.id ?? ''}|${lastVersion.value?.content.length ?? 0}|${lastVersion.value?.reasoning?.length ?? 0}|${last?.active_version_id ?? ''}`
})

function onScroll() {
  const el = scroller.value
  if (!el) return
  const distance = el.scrollHeight - el.scrollTop - el.clientHeight
  const near = distance < 48
  if (near) {
    atBottom.value = true
    unread.value = false
  } else if (atBottom.value) {
    atBottom.value = false
  }
}

function scrollToBottom(smooth = false) {
  const el = scroller.value
  if (!el) return
  el.scrollTo({ top: el.scrollHeight, behavior: smooth ? 'smooth' : 'auto' })
  atBottom.value = true
  unread.value = false
}

watch(contentTick, async () => {
  if (atBottom.value) {
    await nextTick()
    scrollToBottom(false)
  } else if (generatingActive.value) {
    unread.value = true
  }
})

watch(
  () => state.activeId,
  async () => {
    await nextTick()
    scrollToBottom(false)
  },
)

function useStarter(text: string) {
  const id = state.activeId
  if (!id) return
  queueDraft(id, text)
  window.dispatchEvent(new CustomEvent<string>('yuai:fill-draft', { detail: text }))
  nextTick(() => window.dispatchEvent(new Event('yuai:focus-composer')))
}
</script>

<template>
  <div class="chat">
    <div ref="scroller" class="chat-scroll" role="log" aria-live="polite" @scroll="onScroll">
      <!-- 尚未配置任何服务商 -->
      <div v-if="!hasProviders" class="empty connect">
        <div class="connect-card">
          <img class="connect-mark" :src="brandMark" alt="YuAI 标识" width="76" height="76" />
          <h1>连接你的第一个模型</h1>
          <p class="connect-lead">
            添加一个你自己配置的模型服务商即可开始。YuAI 不需要账号、不经过中转服务器，聊天记录只保存在这台电脑上。
          </p>
          <ul class="connect-points">
            <li>内置 <strong>DeepSeek</strong> 与 <strong>OpenAI</strong> 预设，也支持任意 OpenAI Chat Completions 兼容接口</li>
            <li>API Key 保存在 Windows 凭据管理器，不写入数据库、日志或备份</li>
            <li>支持流式回复、多轮上下文、本地历史与用量统计</li>
          </ul>
          <button type="button" class="btn primary connect-btn" @click="openSettings('providers')">添加服务商</button>
          <p class="connect-note">添加前不会产生任何外部请求。</p>
        </div>
      </div>

      <!-- 空白对话 -->
      <div v-else-if="showGreeting" class="empty greeting">
        <img class="greet-mark" :src="brandMark" alt="" width="58" height="58" />
        <h1>{{state.scratch?'临时对话':'今天想聊些什么？'}}</h1>
        <p class="greet-sub">当前模型 · {{ modelLabel(activeModel) }}</p>
        <div class="starters">
          <button v-for="starter in starters" :key="starter.label" type="button" class="starter" @click="useStarter(starter.text)">
            <strong>{{ starter.label }}</strong>
            <span>{{ starter.desc }}</span>
          </button>
        </div>
        <p class="greet-note">点击只会把草稿填入输入框，你可以在发送前继续修改。</p>
      </div>

      <!-- 消息列表 -->
      <div v-else class="thread">
        <MessageItem
          v-for="message in activeMessages"
          :key="message.id"
          :message="message"
          :streaming="Boolean(state.generating && state.generating.messageId === message.id)"
          :busy="Boolean(state.generating)"
        />
      </div>
    </div>

    <button
      v-if="!atBottom && activeMessages.length > 0"
      type="button"
      class="to-bottom"
      title="回到底部"
      aria-label="回到底部"
      @click="scrollToBottom(true)"
    >
      <ArrowDown :size="15" />
      回到底部
      <span v-if="unread" class="unread-dot" />
    </button>
  </div>
</template>

<style scoped>
.chat {
  position: relative;
  flex: 1;
  min-height: 0;
  display: flex;
}

.chat-scroll {
  flex: 1;
  overflow-y: auto;
  overflow-x: hidden;
  padding: 24px 24px 12px;
  scroll-behavior: auto;
}

.thread {
  width: min(var(--content-max), 100%);
  margin: 0 auto;
  padding-bottom: 12px;
}

.empty {
  min-height: 100%;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 20px 0 40px;
}

/* ---------------------------------------------------------------- connect */

.connect-card {
  width: min(560px, 100%);
  padding: 34px 34px 28px;
  border-radius: 20px;
  border: 1px solid var(--border);
  background: var(--panel);
  box-shadow: var(--shadow-soft);
  text-align: center;
  animation: rise-in 0.28s var(--ease);
}

.connect-mark {
  display: block;
  margin: 0 auto 12px;
}

.connect-card h1 {
  font-size: 24px;
  font-weight: 700;
  letter-spacing: 0.01em;
}

.connect-lead {
  margin: 10px auto 18px;
  max-width: 440px;
  font-size: 14.5px;
  line-height: 1.75;
  color: var(--text-2);
}

.connect-points {
  list-style: none;
  padding: 0;
  margin: 0 auto 22px;
  max-width: 460px;
  text-align: left;
  display: flex;
  flex-direction: column;
  gap: 8px;
  font-size: 13.5px;
  line-height: 1.65;
  color: var(--text-2);
}

.connect-points li {
  position: relative;
  padding-left: 18px;
}

.connect-points li::before {
  content: "";
  position: absolute;
  left: 2px;
  top: 9px;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--accent);
}

.connect-points strong {
  color: var(--text);
  font-weight: 600;
}

.connect-btn {
  height: 42px;
  padding: 0 26px;
  font-size: 15px;
}

.connect-note {
  margin-top: 12px;
  font-size: 12.5px;
  color: var(--text-3);
}

/* --------------------------------------------------------------- greeting */

.greeting {
  flex-direction: column;
  text-align: center;
  gap: 2px;
}

.greet-mark {
  margin-bottom: 10px;
  opacity: 0.95;
}

.greeting h1 {
  font-size: 28px;
  font-weight: 700;
  letter-spacing: 0.01em;
}

.greet-sub {
  margin-top: 6px;
  font-size: 14px;
  color: var(--text-2);
}

.starters {
  display: flex;
  gap: 10px;
  flex-wrap: wrap;
  justify-content: center;
  margin-top: 26px;
  width: min(660px, 100%);
}

.starter {
  flex: 1 1 180px;
  max-width: 220px;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 2px;
  padding: 12px 14px;
  border-radius: 13px;
  border: 1px solid var(--border);
  background: var(--panel);
  text-align: left;
  transition: border-color 0.16s var(--ease), background-color 0.16s var(--ease), transform 0.16s var(--ease);
}

.starter strong {
  font-size: 14.5px;
  font-weight: 600;
  color: var(--text);
}

.starter span {
  font-size: 12.5px;
  color: var(--text-3);
  line-height: 1.5;
}

.starter:hover {
  border-color: var(--accent-border);
  background: var(--panel-hover);
  transform: translateY(-1px);
}

.starter:hover strong {
  color: var(--accent);
}

.greet-note {
  margin-top: 18px;
  font-size: 12.5px;
  color: var(--text-3);
}

/* ------------------------------------------------------------- to bottom */

.to-bottom {
  position: absolute;
  right: 26px;
  bottom: 14px;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 34px;
  padding: 0 12px;
  border-radius: 999px;
  border: 1px solid var(--border-strong);
  background: var(--panel);
  color: var(--text);
  font-size: 12.5px;
  box-shadow: var(--shadow-soft);
  transition: background-color 0.16s var(--ease);
  z-index: 5;
}

.to-bottom:hover {
  background: var(--panel-hover);
}

.unread-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--accent);
}

@media (max-width: 640px) {
  .chat-scroll {
    padding: 16px 14px 8px;
  }

  .connect-card {
    padding: 26px 20px 22px;
  }

  .greeting h1 {
    font-size: 24px;
  }

  .starter {
    flex: 1 1 100%;
    max-width: none;
  }
}
</style>
