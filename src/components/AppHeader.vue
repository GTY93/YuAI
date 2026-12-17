<script setup lang="ts">
import {
  Check,
  ChevronDown,
  Moon,
  PanelLeft,
  Plus,
  RefreshCw,
  Settings,
  Sun,
} from '@lucide/vue'
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import ActionMenu, { type MenuItem } from '@/components/ActionMenu.vue'
import {
  toggleScratch, activeConversation,
  activeModel,
  deleteConversation,
  editSystemPrompt,
  exportConversation,
  openSettings,
  providerById,
  refreshModels,
  renameConversation,
  selectModel,
  state,
  togglePin,
  updateSettings,
} from '@/stores/app'

const modelMenuOpen = ref(false)
const trigger = ref<HTMLElement | null>(null)
const panel = ref<HTMLElement | null>(null)
const position = ref({ top: 0, left: 0 })
const refreshing = ref<string | null>(null)

import { modelList } from '@/lib/chatExtras'
const filter=ref('')
const stars=ref<Record<string,string[]>>(JSON.parse(localStorage.getItem('chat.models')||'{}'))
function mark(id:string,m:string){
  const list=stars.value[id]??[]
  stars.value[id]=list.includes(m)?list.filter(x=>x!==m):[...list,m]
  localStorage.setItem('chat.models',JSON.stringify(stars.value))
}
function resetStars(){stars.value={};filter.value=''}
onMounted(()=>window.addEventListener('yuai:reset-extras',resetStars))
onBeforeUnmount(()=>window.removeEventListener('yuai:reset-extras',resetStars))
const providerModels = computed(() =>
  state.providers.map((provider) => {
    const models = [...provider.models]
    if (provider.model_id && !models.includes(provider.model_id)) models.unshift(provider.model_id)
    return { provider, models:modelList(models,provider.model_id,stars.value[provider.id]??[],filter.value) }
  }),
)

function detach() {
  document.removeEventListener('pointerdown', onDocPointer, true)
  document.removeEventListener('keydown', onKey, true)
  window.removeEventListener('resize', closeModelMenu)
  window.removeEventListener('scroll', closeModelMenu, true)
}

function closeModelMenu() {
  modelMenuOpen.value = false
  detach()
}

function onDocPointer(event: PointerEvent) {
  const target = event.target as Node
  if (panel.value?.contains(target) || trigger.value?.contains(target)) return
  closeModelMenu()
}

function onKey(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    event.stopPropagation()
    closeModelMenu()
    trigger.value?.focus()
  }
}

function place() {
  const rect = trigger.value?.getBoundingClientRect()
  const el = panel.value
  if (!rect || !el) return
  const width = el.offsetWidth
  const height = el.offsetHeight
  let left = Math.max(8, Math.min(rect.left, window.innerWidth - width - 8))
  let top = rect.bottom + 8
  if (top + height > window.innerHeight - 8) {
    top = Math.max(8, rect.top - height - 8)
  }
  position.value = { top, left }
}

async function toggleModelMenu() {
  if (modelMenuOpen.value) {
    closeModelMenu()
    return
  }
  modelMenuOpen.value = true
  await nextTick()
  place()
  document.addEventListener('pointerdown', onDocPointer, true)
  document.addEventListener('keydown', onKey, true)
  window.addEventListener('resize', closeModelMenu)
  window.addEventListener('scroll', closeModelMenu, true)
}

async function choose(providerId: string, modelId: string) {
  closeModelMenu()
  await selectModel(providerId, modelId)
}

async function refresh(providerId: string) {
  refreshing.value = providerId
  try {
    await refreshModels(providerId)
  } finally {
    refreshing.value = null
  }
}

const isDark = computed(() => document.documentElement.dataset.theme !== 'light')

function toggleTheme() {
  void updateSettings({ theme: isDark.value ? 'light' : 'dark' })
}

function toggleSidebar() {
  if (state.narrow) {
    state.sidebarDrawerOpen = !state.sidebarDrawerOpen
  } else {
    state.sidebarCollapsed = !state.sidebarCollapsed
  }
}

const conversationMenu = computed<MenuItem[]>(() => {
  const conversation = activeConversation.value
  if (!conversation) return []
  return [
    { label: '重命名', action: () => void renameConversation(conversation.id, conversation.title) },
    { label: conversation.pinned ? '取消置顶' : '置顶对话', action: () => void togglePin(conversation) },
    { label: '系统提示词…', action: () => void editSystemPrompt(conversation) },
    { label: '导出 Markdown', action: () => void exportConversation(conversation) },
    { divider: true },
    { label: '删除对话', danger: true, action: () => void deleteConversation(conversation) },
  ]
})

function onGlobalKey(event: KeyboardEvent) {
  if (event.key === 'Escape' && modelMenuOpen.value) closeModelMenu()
}

onMounted(() => window.addEventListener('keydown', onGlobalKey))
onBeforeUnmount(() => {
  window.removeEventListener('keydown', onGlobalKey)
  detach()
})
</script>

<template>
  <header class="topbar">
    <button
      type="button"
      class="icon-btn"
      :title="state.narrow ? '打开对话列表' : state.sidebarCollapsed ? '展开侧栏' : '收起侧栏'"
      :aria-label="state.narrow ? '打开对话列表' : state.sidebarCollapsed ? '展开侧栏' : '收起侧栏'"
      @click="toggleSidebar"
    >
      <PanelLeft :size="19" />
    </button>

    <button
      ref="trigger"
      type="button"
      class="model-trigger"
      :class="{ open: modelMenuOpen }"
      title="切换当前模型"
      aria-haspopup="listbox"
      :aria-expanded="modelMenuOpen"
      @click="toggleModelMenu"
    >
      <template v-if="state.providers.length">
        <span class="model-provider">{{ providerById(activeModel?.provider_id)?.name ?? '未选择服务商' }}</span>
        <span class="model-name">{{ activeModel?.model_id ?? '未选择模型' }}</span>
      </template>
      <template v-else>
        <span class="model-name">添加服务商</span>
      </template>
      <ChevronDown :size="16" class="chev" />
    </button>

    <span class="topbar-spacer" />
    <button class="mode" :disabled="!!state.generating" :class="{on:state.scratch}" @click="toggleScratch" title="临时消息只保留在内存中，仍会发送给服务商">{{state.scratch?'退出临时对话':'临时对话'}}</button>

    <button
      v-if="activeConversation"
      type="button"
      class="icon-btn"
      :title="isDark ? '切换到浅色外观' : '切换到深色外观'"
      :aria-label="isDark ? '切换到浅色外观' : '切换到深色外观'"
      @click="toggleTheme"
    >
      <Sun v-if="isDark" :size="18" />
      <Moon v-else :size="18" />
    </button>

    <ActionMenu v-if="activeConversation && !state.scratch" :items="conversationMenu" label="会话菜单" />

    <Teleport to="body">
      <div
        v-if="modelMenuOpen"
        ref="panel"
        class="model-panel"
        role="listbox"
        aria-label="选择模型"
        :style="{ top: `${position.top}px`, left: `${position.left}px` }"
        @click.stop
      >
        <template v-if="state.providers.length">
          <div class="panel-head">
            <span>选择模型</span>
            <button type="button" class="link-btn" @click="closeModelMenu(); openSettings('providers')">
              <Settings :size="13" />
              管理服务商
            </button>
          </div>
          <input v-model="filter" class="input" placeholder="搜索模型 · 星标优先" aria-label="搜索模型" style="margin:6px 14px;width:calc(100% - 28px)">
          <div class="panel-body">
            <section v-for="entry in providerModels" :key="entry.provider.id" class="provider-block">
              <div class="provider-head">
                <div class="provider-meta">
                  <strong>{{ entry.provider.name }}</strong>
                  <span class="provider-host">{{ entry.provider.base_url }}</span>
                </div>
                <button
                  type="button"
                  class="icon-btn tiny"
                  :title="`刷新「${entry.provider.name}」的模型列表`"
                  :aria-label="`刷新「${entry.provider.name}」的模型列表`"
                  :disabled="refreshing === entry.provider.id"
                  @click.stop="refresh(entry.provider.id)"
                >
                  <RefreshCw :size="14" :class="{ spinning: refreshing === entry.provider.id }" />
                </button>
              </div>
              <button
                v-for="model in entry.models"
                :key="model"
                type="button"
                class="model-row"
                :class="{ selected: activeModel?.provider_id === entry.provider.id && activeModel?.model_id === model }"
                role="option"
                :aria-selected="activeModel?.provider_id === entry.provider.id && activeModel?.model_id === model"
                @click="choose(entry.provider.id, model)"
              >
                <span title="切换星标" style="color:var(--accent);padding:4px" @click.stop="mark(entry.provider.id,model)">{{ stars[entry.provider.id]?.includes(model)?'★':'☆' }}</span>
                <span class="model-row-name">{{ model }}</span>
                <Check
                  v-if="activeModel?.provider_id === entry.provider.id && activeModel?.model_id === model"
                  :size="16"
                  class="check"
                />
              </button>
              <p v-if="!entry.provider.key_configured" class="provider-warn">尚未配置 API Key，发送前需要先到设置中录入。</p>
            </section>
          </div>
        </template>
        <template v-else>
          <div class="panel-empty">
            <img src="@/assets/brand/yuai-mark.png" alt="" width="44" height="44" />
            <strong>还没有配置服务商</strong>
            <p>添加 DeepSeek、OpenAI 或任意 OpenAI 兼容接口后即可开始对话。</p>
            <button type="button" class="btn primary small" @click="closeModelMenu(); openSettings('providers')">
              <Plus :size="15" />
              添加服务商
            </button>
          </div>
        </template>
      </div>
    </Teleport>
  </header>
</template>

<style scoped>
.topbar {
  height: var(--header-height);
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 18px 0 14px;
  border-bottom: 1px solid var(--border);
  background: var(--bg);
}

.topbar-spacer {
  flex: 1;
}

.model-trigger {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  max-width: min(52vw, 520px);
  height: 38px;
  padding: 0 10px 0 12px;
  border-radius: 10px;
  border: 1px solid transparent;
  transition: background-color 0.16s var(--ease), border-color 0.16s var(--ease);
}

.model-trigger:hover,
.model-trigger.open {
  background: var(--panel);
  border-color: var(--border);
}

.model-provider {
  font-size: 13px;
  color: var(--text-2);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  max-width: 130px;
}

.model-name {
  font-size: 14.5px;
  font-weight: 600;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  font-family: var(--font-mono);
  letter-spacing: -0.01em;
}

.chev {
  color: var(--text-3);
  flex: none;
}

.model-panel {
  position: fixed;
  z-index: 1900;
  width: 340px;
  max-width: calc(100vw - 16px);
  border-radius: 14px;
  border: 1px solid var(--border);
  background: var(--panel);
  box-shadow: var(--shadow);
  overflow: hidden;
  animation: rise-in 0.15s var(--ease);
  display: flex;
  flex-direction: column;
  max-height: min(70vh, 480px);
}

.panel-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 12px 14px 10px;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-3);
  border-bottom: 1px solid var(--border);
}

.link-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 12.5px;
  color: var(--accent);
  border-radius: 6px;
  padding: 2px 4px;
}

.link-btn:hover {
  text-decoration: underline;
}

.panel-body {
  overflow-y: auto;
  padding: 6px;
}

.provider-block + .provider-block {
  margin-top: 4px;
  border-top: 1px solid var(--border);
  padding-top: 6px;
}

.provider-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 8px 8px 4px;
}

.provider-meta {
  display: flex;
  flex-direction: column;
  min-width: 0;
  line-height: 1.4;
}

.provider-meta strong {
  font-size: 13.5px;
  font-weight: 600;
}

.provider-host {
  font-size: 11.5px;
  color: var(--text-3);
  font-family: var(--font-mono);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.icon-btn.tiny {
  width: 28px;
  height: 28px;
  border-radius: 7px;
}

.spinning {
  animation: spin 0.9s linear infinite;
}

.model-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  width: 100%;
  min-height: 36px;
  padding: 6px 10px;
  border-radius: 8px;
  font-size: 13.5px;
  font-family: var(--font-mono);
  text-align: left;
  color: var(--text);
}

.model-row:hover {
  background: var(--panel-hover);
}

.model-row.selected {
  color: var(--accent);
  background: var(--accent-soft);
  font-weight: 600;
}

.model-row-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.check {
  flex: none;
}

.provider-warn {
  margin: 2px 8px 6px;
  font-size: 12px;
  color: var(--warn);
}

.panel-empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 22px 20px 24px;
  text-align: center;
}

.panel-empty strong {
  font-size: 15px;
}

.panel-empty p {
  font-size: 13px;
  color: var(--text-2);
  line-height: 1.6;
  margin-bottom: 4px;
}
</style>
