<script setup lang="ts">
import {
  ChevronLeft,
  ChevronRight,
  CircleAlert,
  CircleStop, Pencil, GitBranch, Trash2,
  Copy,
  RefreshCw,
  RotateCcw,
  Sparkles,
  TriangleAlert,
} from '@lucide/vue'
import { computed, ref, watch } from 'vue'
import MarkdownBody from '@/components/MarkdownBody.vue'
import { openExternal } from '@/lib/bridge'
import { copyText } from '@/lib/clipboard'
import {
  errorKindLabel,
  formatCosts,
  formatDateTime,
  formatMoney,
  formatNumber,
  usageLabel,
  versionCost,
} from '@/lib/format'
import type { Message } from '@/lib/types'
import { branchMessage, removeTurn, askConfirm, handleError, openSettings, regenerate, state, switchVersion } from '@/stores/app'

const props = defineProps<{ message: Message; streaming: boolean; busy: boolean }>()

const copied = ref(false)
const usageOpen = ref(false)

const version = computed(() => {
  const active = props.message.versions.find((item) => item.id === props.message.active_version_id)
  return active ?? props.message.versions[props.message.versions.length - 1]
})

const versions = computed(() => props.message.versions)
const activeIndex = computed(() => versions.value.findIndex((item) => item.id === version.value?.id))
const content = computed(() => version.value?.content ?? '')
const reasoning = computed(() => version.value?.reasoning ?? '')
const cost = computed(() => (version.value ? versionCost(version.value) : { state: 'no_usage' as const, costs: [] }))
const authIssue = computed(() => ['auth', 'credential'].includes(version.value?.error_kind ?? ''))

const elapsed=ref(0)
let started=0
watch(()=>[props.streaming,reasoning.value.length>0,!!content.value,version.value?.id] as const,([live,reason,answered,id],old)=>{
 if(old?.[3]!==id){elapsed.value=0;started=0}
 if(live&&reason&&!answered&&!started)started=performance.now()
 if(started&&(answered||!live)){elapsed.value=Math.ceil((performance.now()-started)/1000);started=0}
},{immediate:true})
async function copy() {
  const ok = await copyText(content.value)
  if (!ok) return
  copied.value = true
  window.setTimeout(() => {
    copied.value = false
  }, 1600)
}

async function step(direction: number) {
  const next = versions.value[activeIndex.value + direction]
  if (!next) return
  usageOpen.value = false
  await switchVersion(props.message.id, next.id)
}

async function onLink(url: string) {
  const choice = await askConfirm({
    title: '打开外部链接',
    body: url,
    detail: '链接将在系统默认浏览器中打开。请确认来源可信，不要在外部页面输入你的 API Key。',
    buttons: [
      { label: '在浏览器中打开', value: 'open', kind: 'primary' },
      { label: '取消', value: 'cancel', kind: 'ghost' },
    ],
  })
  if (choice !== 'open') return
  try {
    await openExternal(url)
  } catch (error) {
    handleError(error, '无法打开外部链接')
  }
}
</script>

<template>
  <div v-if="message.role === 'user'" class="msg user">
    <div class="bubble">{{ content }}</div>
    <div class="actions">
      <button class="chip" title="复制" @click="copy"><Copy :size="14"/>{{copied?'已复制':''}}</button>
      <button v-if="!state.scratch" class="chip" :disabled="busy" title="在新分支中编辑，保留原对话" @click="branchMessage(message.id,true)"><Pencil :size="14"/></button>
      <button class="chip" :disabled="busy" title="删除这一轮" @click="removeTurn(message.id)"><Trash2 :size="14"/></button>
    </div>
  </div>

  <article v-else class="msg assistant" :aria-busy="streaming">
    <details v-if="reasoning && state.settings.show_reasoning" class="reasoning">
      <summary>
        <Sparkles :size="14" />
        {{streaming&&!content?"正在思考":"推理摘要"}} {{elapsed?elapsed+" 秒":""}}
        <span class="reasoning-hint">服务商返回</span>
      </summary>
      <div class="reasoning-body">{{ reasoning }}</div>
    </details>

    <div v-if="content" class="assistant-body" :class="{ streaming }">
      <MarkdownBody :content="content" @link="onLink" />
      <span v-if="streaming" class="caret" aria-hidden="true" />
    </div>
    <div v-else-if="streaming" class="thinking">
      <span class="spinner" />
      {{ reasoning ? '正在整理回答…' : '正在思考…' }}
    </div>

    <div v-if="version.status === 'error' && !streaming" class="error-card" role="alert">
      <div class="error-head">
        <CircleAlert :size="17" />
        <strong>{{ errorKindLabel(version.error_kind) }}</strong>
      </div>
      <p class="error-message">{{ version.error_message || '生成失败，请稍后重试。' }}</p>
      <p v-if="version.error_hint" class="error-hint">{{ version.error_hint }}</p>
      <div class="error-actions">
        <button type="button" class="btn small" :disabled="busy" @click="regenerate(message.id)">
          <RotateCcw :size="14" />
          重试
        </button>
        <button v-if="authIssue" type="button" class="btn small" @click="openSettings('providers')">打开服务商设置</button>
      </div>
    </div>

    <p v-else-if="version.status === 'stopped' && !streaming" class="status-note">
      <CircleStop :size="14" />
      已停止生成，已保留上面的内容。可以继续追问，或点击「重新生成」。
    </p>

    <p v-else-if="version.status === 'interrupted' && !streaming" class="status-note warn">
      <TriangleAlert :size="14" />
      {{ version.error_message || '生成被中断，已保留已有内容。' }}
      <button type="button" class="inline-link" :disabled="busy" @click="regenerate(message.id)">重试</button>
    </p>

    <p v-if="version.context_trimmed > 0" class="status-note muted">
      本次请求按设置只携带最近 {{ state.settings.context_rounds }} 轮上下文（省略了更早的 {{ version.context_trimmed }} 轮，本地历史未改动）。
    </p>

    <footer v-if="!streaming || content" class="msg-footer">
      <div class="actions">
        <button v-if="!state.scratch" class="chip" :disabled="busy" title="从这里新建分支" @click="branchMessage(message.id)"><GitBranch :size="14"/></button>
        <button class="chip" :disabled="busy" title="删除回答" @click="removeTurn(message.id)"><Trash2 :size="14"/></button>
        <button v-if="content" type="button" class="chip" title="复制当前回答" @click="copy">
          <Copy :size="13" />
          {{ copied ? '已复制' : '复制' }}
        </button>
        <button type="button" class="chip" :disabled="busy || streaming" title="基于同一上下文重新生成一个新版本" @click="regenerate(message.id)">
          <RefreshCw :size="13" />
          重新生成
        </button>
        <button
          type="button"
          class="chip usage-chip"
          :class="{ open: usageOpen }"
          :title="`查看用量与费用估算：${usageLabel(version)}`"
          :aria-expanded="usageOpen"
          @click="usageOpen = !usageOpen"
        >
          <span class="usage-tag">用量</span>
          <span class="usage-text">{{ usageLabel(version) }}</span>
        </button>
      </div>
      <div v-if="versions.length > 1" class="versions" aria-label="回答版本">
        <button
          type="button"
          class="icon-btn tiny"
          :disabled="activeIndex <= 0"
          title="查看上一版"
          aria-label="查看上一版"
          @click="step(-1)"
        >
          <ChevronLeft :size="15" />
        </button>
        <span class="version-count">{{ activeIndex + 1 }} / {{ versions.length }}</span>
        <button
          type="button"
          class="icon-btn tiny"
          :disabled="activeIndex >= versions.length - 1"
          title="查看下一版"
          aria-label="查看下一版"
          @click="step(1)"
        >
          <ChevronRight :size="15" />
        </button>
      </div>
    </footer>

    <div v-if="usageOpen" class="usage-pop">
      <div class="usage-grid">
        <span>模型</span>
        <strong>{{ version.provider_name || '未记录' }} · {{ version.model_id || '未记录' }}</strong>
        <span>输入 Token</span>
        <strong>{{ version.prompt_tokens != null ? formatNumber(version.prompt_tokens) : '未提供' }}</strong>
        <span>输出 Token</span>
        <strong>{{ version.completion_tokens != null ? formatNumber(version.completion_tokens) : '未提供' }}</strong>
        <span>合计 Token</span>
        <strong>{{ version.total_tokens != null ? formatNumber(version.total_tokens) : '未提供' }}</strong>
        <span>单价快照</span>
        <strong v-if="version.price_input != null && version.price_output != null">
          输入 {{ formatMoney(version.price_input, version.price_currency ?? 'CNY') }} / 百万 · 输出
          {{ formatMoney(version.price_output, version.price_currency ?? 'CNY') }} / 百万
        </strong>
        <strong v-else>未设置单价</strong>
        <span>估算费用</span>
        <strong v-if="cost.state === 'ok'" class="cost-ok">≈ {{ formatCosts(cost.costs) }}</strong>
        <strong v-else-if="cost.state === 'no_usage'" class="cost-unknown">未提供用量，无法估算</strong>
        <strong v-else class="cost-unknown">未设置单价，无法估算</strong>
        <span>生成时间</span>
        <strong>{{ formatDateTime(version.created_at) }}</strong>
      </div>
      <p class="usage-note">
        费用按生成时保存的单价快照估算，实际金额以服务商账单为准；未提供用量或单价时不会按 0 元计算。
      </p>
    </div>
  </article>
</template>

<style scoped>
.msg {
  animation: rise-in 0.2s var(--ease);
}

.msg.user {
  display: flex;
  justify-content: flex-end;
  margin: 22px 0 10px;
}

.bubble {
  max-width: 86%;
  padding: 10px 16px;
  border-radius: 16px 16px 5px 16px;
  background: var(--user-bubble);
  border: 1px solid var(--border);
  font-size: 15.5px;
  line-height: 1.65;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.msg.assistant {
  position: relative;
  margin: 4px 0 26px;
  min-width: 0;
}

.assistant-body {
  position: relative;
}

.caret {
  display: inline-block;
  width: 7px;
  height: 1.05em;
  margin-left: 2px;
  vertical-align: -0.15em;
  border-radius: 1px;
  background: var(--accent);
  animation: blink 1s steps(2, start) infinite;
}

/* 末块是段落/列表/引用时，把光标接在文字末尾而不是另起一行 */
.assistant-body.streaming .md-body > p:last-child::after,
.assistant-body.streaming .md-body > h1:last-child::after,
.assistant-body.streaming .md-body > h2:last-child::after,
.assistant-body.streaming .md-body > h3:last-child::after,
.assistant-body.streaming .md-body > h4:last-child::after,
.assistant-body.streaming .md-body > ul:last-child > li:last-child::after,
.assistant-body.streaming .md-body > ol:last-child > li:last-child::after,
.assistant-body.streaming .md-body > blockquote:last-child > p:last-child::after {
  content: "";
  display: inline-block;
  width: 7px;
  height: 1.05em;
  margin-left: 3px;
  vertical-align: -0.15em;
  border-radius: 1px;
  background: var(--accent);
  animation: blink 1s steps(2, start) infinite;
}

.assistant-body.streaming:has(.md-body > p:last-child) > .caret,
.assistant-body.streaming:has(.md-body > h1:last-child) > .caret,
.assistant-body.streaming:has(.md-body > h2:last-child) > .caret,
.assistant-body.streaming:has(.md-body > h3:last-child) > .caret,
.assistant-body.streaming:has(.md-body > h4:last-child) > .caret,
.assistant-body.streaming:has(.md-body > ul:last-child) > .caret,
.assistant-body.streaming:has(.md-body > ol:last-child) > .caret,
.assistant-body.streaming:has(.md-body > blockquote:last-child) > .caret {
  display: none;
}

@keyframes blink {
  50% {
    opacity: 0;
  }
}

.thinking {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  padding: 4px 0;
  font-size: 14px;
  color: var(--text-2);
}

.reasoning {
  margin: 0 0 12px;
  border-radius: 10px;
  border: 1px solid var(--border);
  background: var(--panel);
  overflow: hidden;
}

.reasoning summary {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 8px 12px;
  font-size: 13px;
  font-weight: 600;
  color: var(--text-2);
  cursor: pointer;
  list-style: none;
  user-select: none;
}

.reasoning summary::-webkit-details-marker {
  display: none;
}

.reasoning summary:hover {
  color: var(--text);
}

.reasoning-hint {
  margin-left: auto;
  font-size: 11.5px;
  font-weight: 400;
  color: var(--text-3);
}

.reasoning-body {
  padding: 2px 12px 12px;
  font-size: 13.5px;
  line-height: 1.7;
  color: var(--text-2);
  white-space: pre-wrap;
  max-height: 280px;
  overflow-y: auto;
  border-top: 1px solid var(--border);
  padding-top: 10px;
}

.msg-footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
  margin-top: 8px;
}

.actions {
  display: flex;
  align-items: center;
  gap: 4px;
  flex-wrap: wrap;
}

.chip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 28px;
  padding: 0 8px;
  border-radius: 7px;
  font-size: 12.5px;
  color: var(--text-3);
  transition: background-color 0.14s var(--ease), color 0.14s var(--ease);
}

.chip:hover:not(:disabled) {
  background: var(--panel-hover);
  color: var(--text);
}

.chip:disabled {
  opacity: 0.45;
}

.chip.open {
  background: var(--panel-hover);
  color: var(--text);
}

.usage-chip {
  gap: 6px;
  max-width: 100%;
}

.usage-tag {
  color: var(--text-3);
}

.usage-text {
  color: var(--text-2);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  max-width: 320px;
}

.versions {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  color: var(--text-3);
}

.icon-btn.tiny {
  width: 26px;
  height: 26px;
  border-radius: 7px;
}

.version-count {
  font-size: 12px;
  font-variant-numeric: tabular-nums;
  min-width: 34px;
  text-align: center;
}

.status-note {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
  margin-top: 8px;
  font-size: 12.5px;
  color: var(--text-3);
}

.status-note.warn {
  color: var(--warn);
}

.status-note.muted {
  color: var(--text-3);
}

.inline-link {
  color: var(--accent);
  font-size: 12.5px;
  text-decoration: underline;
  text-underline-offset: 2px;
}

.error-card {
  margin-top: 6px;
  padding: 12px 14px;
  border-radius: 12px;
  border: 1px solid color-mix(in srgb, var(--danger) 38%, transparent);
  background: var(--danger-soft);
}

.error-head {
  display: flex;
  align-items: center;
  gap: 6px;
  color: var(--danger);
  font-size: 13.5px;
}

.error-message {
  margin-top: 6px;
  font-size: 14px;
  color: var(--text);
  overflow-wrap: anywhere;
}

.error-hint {
  margin-top: 4px;
  font-size: 13px;
  color: var(--text-2);
}

.error-actions {
  display: flex;
  gap: 8px;
  margin-top: 10px;
}

.usage-pop {
  margin-top: 8px;
  padding: 12px 14px;
  border-radius: 12px;
  border: 1px solid var(--border);
  background: var(--panel);
  animation: rise-in 0.15s var(--ease);
}

.usage-grid {
  display: grid;
  grid-template-columns: 92px minmax(0, 1fr);
  gap: 6px 12px;
  font-size: 13px;
  line-height: 1.6;
}

.usage-grid span {
  color: var(--text-3);
}

.usage-grid strong {
  font-weight: 500;
  color: var(--text);
  overflow-wrap: anywhere;
}

.cost-ok {
  color: var(--accent) !important;
}

.cost-unknown {
  color: var(--warn) !important;
}

.usage-note {
  margin-top: 10px;
  font-size: 12px;
  line-height: 1.6;
  color: var(--text-3);
}
</style>
