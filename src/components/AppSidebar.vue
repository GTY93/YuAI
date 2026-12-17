<script setup lang="ts">
import { Plus, Pin, PinOff, Search, Settings, X } from '@lucide/vue'
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import brandMark from '@/assets/brand/yuai-mark.png'
import ActionMenu, { type MenuItem } from '@/components/ActionMenu.vue'
import { groupConversations } from '@/lib/format'
import type { Conversation } from '@/lib/types'
import {
  deleteConversation,
  editSystemPrompt,
  exportConversation,
  newConversation,
  openSettings,
  pinnedConversations,
  renameConversation,
  searchConversations,
  selectConversation,
  state,
  togglePin,
  unpinnedConversations,
} from '@/stores/app'

const query = ref('')
const searchInput = ref<HTMLInputElement | null>(null)

import { askPrompt } from '@/stores/app'
const labels=ref<Record<string,string>>(JSON.parse(localStorage.getItem('chat.labels')||'{}'))
const starred=ref<string[]>(JSON.parse(localStorage.getItem('chat.stars')||'[]'))
const view=ref('')
const groups=computed(()=>[...new Set(Object.values(labels.value))].filter(Boolean))
function saveTags(){
  localStorage.setItem('chat.labels',JSON.stringify(labels.value))
  localStorage.setItem('chat.stars',JSON.stringify(starred.value))
  if(view.value.startsWith('g:')&&!groups.value.includes(view.value.slice(2)))view.value=''
}
function star(id:string){
  starred.value=starred.value.includes(id)?starred.value.filter(x=>x!==id):[...starred.value,id]
  saveTags()
}
async function group(id:string){
  const name=await askPrompt({title:'移动到分组',label:'输入分组名，留空移出',value:labels.value[id]||''})
  if(name===null)return
  if(name.trim()) labels.value[id]=name.trim().slice(0,30)
  else delete labels.value[id]
  saveTags()
}
function removeLabel(event:Event){
  const id=(event as CustomEvent<string>).detail
  delete labels.value[id]
  starred.value=starred.value.filter(x=>x!==id)
  saveTags()
}
function reset(){view.value='';labels.value={};starred.value=[]}
onMounted(()=>{window.addEventListener('yuai:remove-label',removeLabel);window.addEventListener('yuai:reset-extras',reset)})
onBeforeUnmount(()=>{window.removeEventListener('yuai:remove-label',removeLabel);window.removeEventListener('yuai:reset-extras',reset)})
const sections = computed(() => {
  if(view.value){
    const items=(state.searchResults??state.conversations).filter(c=>view.value==='star'?starred.value.includes(c.id):labels.value[c.id]===view.value.slice(2))
    return [{label:'已筛选 · '+items.length,items}]
  }
  if (state.searchResults !== null) {
    const label = state.searching ? '搜索中…' : `搜索结果 · ${state.searchResults.length}`
    return [{ label, items: state.searchResults }]
  }
  const out: Array<{ label: string; items: Conversation[] }> = []
  if (pinnedConversations.value.length) out.push({ label: '置顶', items: pinnedConversations.value })
  for (const group of groupConversations(unpinnedConversations.value)) {
    out.push({ label: group.label, items: group.items })
  }
  return out
})

function onSearchInput() {
  void searchConversations(query.value)
}

function clearSearch() {
  query.value = ''
  void searchConversations('')
  searchInput.value?.focus()
}

function isStreaming(id: string) {
  return state.generating?.conversationId === id
}

function menuItems(conversation: Conversation): MenuItem[] {
  return [
    { label: starred.value.includes(conversation.id)?'取消收藏':'收藏对话',action:()=>star(conversation.id) },
    { label: '移动到分组…',action:()=>void group(conversation.id) },
    { label: '重命名', action: () => void renameConversation(conversation.id, conversation.title) },
    { label: conversation.pinned ? '取消置顶' : '置顶对话', action: () => void togglePin(conversation) },
    { label: '系统提示词…', action: () => void editSystemPrompt(conversation) },
    { label: '导出 Markdown', action: () => void exportConversation(conversation) },
    { divider: true },
    { label: '删除对话', danger: true, action: () => void deleteConversation(conversation) },
  ]
}

function focusSearch() {
  searchInput.value?.focus()
  searchInput.value?.select()
}

onMounted(() => window.addEventListener('yuai:focus-search', focusSearch))
onBeforeUnmount(() => window.removeEventListener('yuai:focus-search', focusSearch))
</script>

<template>
  <aside class="sidebar" aria-label="对话与导航">
    <div class="brand">
      <img class="brand-mark" :src="brandMark" alt="YuAI 标识" width="36" height="36" draggable="false" />
      <div class="brand-text">
        <strong>YuAI</strong>
        <span>宇见智能</span>
      </div>
    </div>

    <button type="button" class="btn primary new-chat" title="新建对话（Ctrl+N）" @click="newConversation">
      <Plus :size="17" />
      新建对话
    </button>

    <label class="search">
      <Search :size="15" class="search-icon" />
      <input
        ref="searchInput"
        v-model="query"
        type="text"
        placeholder="搜索对话"
        aria-label="搜索对话"
        autocomplete="off"
        spellcheck="false"
        @input="onSearchInput"
        @keydown.esc="clearSearch"
      />
      <button v-if="query" type="button" class="search-clear" aria-label="清空搜索" title="清空搜索" @click="clearSearch">
        <X :size="13" />
      </button>
      <kbd v-else>Ctrl K</kbd>
    </label>

    <select v-model="view" aria-label="对话分组" style="background:var(--surface);color:var(--text);padding:7px;border-radius:8px;margin:6px 12px">
      <option value="">全部对话</option><option value="star">★ 我的收藏</option>
      <option v-for="g in groups" :key="g" :value="'g:'+g">{{g}}</option>
    </select>
    <nav class="list" aria-label="历史对话">
      <template v-for="section in sections" :key="section.label">
        <div class="group-label">{{ section.label }}</div>
        <p v-if="!section.items.length" class="empty-hint">
          {{ state.searchQuery ? `没有找到包含「${state.searchQuery}」的对话` : '还没有对话，点击「新建对话」开始。' }}
        </p>
        <div
          v-for="conversation in section.items"
          :key="conversation.id"
          class="conv-row"
          :class="{ active: conversation.id === state.activeId }"
        >
          <button
            type="button"
            class="conv-main"
            :title="conversation.title"
            :aria-current="conversation.id === state.activeId ? 'true' : undefined"
            @click="selectConversation(conversation.id)"
          >
            <Pin v-if="conversation.pinned" :size="12" class="pin-flag" aria-hidden="true" />
            <span class="conv-title">{{ conversation.title }}</span>
            <span v-if="isStreaming(conversation.id)" class="live-dot" title="正在生成回复" aria-label="正在生成回复" />
          </button>
          <div class="conv-actions">
            <button
              type="button"
              class="row-btn"
              :title="conversation.pinned ? '取消置顶' : '置顶'"
              :aria-label="conversation.pinned ? '取消置顶' : '置顶'"
              @click.stop="togglePin(conversation)"
            >
              <PinOff v-if="conversation.pinned" :size="14" />
              <Pin v-else :size="14" />
            </button>
            <ActionMenu :items="menuItems(conversation)" label="对话操作" />
          </div>
        </div>
      </template>
    </nav>

    <div class="sidebar-foot">
      <button type="button" class="btn ghost foot-btn" title="设置（服务商、外观、网络与数据）" @click="openSettings('providers')">
        <Settings :size="17" />
        设置
      </button>
    </div>
  </aside>
</template>

<style scoped>
.sidebar {
  width: var(--sidebar-width);
  flex: none;
  height: 100%;
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 20px 12px 14px;
  background: var(--sidebar);
  border-right: 1px solid var(--border);
  min-height: 0;
}

.brand {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 0 6px 8px;
}

.brand-mark {
  width: 36px;
  height: 36px;
  flex: none;
  user-select: none;
}

.brand-text {
  display: flex;
  flex-direction: column;
  line-height: 1.25;
}

.brand-text strong {
  font-size: 20px;
  font-weight: 700;
  letter-spacing: 0.01em;
}

.brand-text span {
  font-size: 12.5px;
  color: var(--text-2);
}

.new-chat {
  height: 42px;
  width: 100%;
  font-size: 14.5px;
  margin-bottom: 2px;
}

.search {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 38px;
  padding: 0 10px;
  border-radius: 10px;
  border: 1px solid transparent;
  background: var(--panel-hover);
  transition: border-color 0.16s var(--ease), background-color 0.16s var(--ease);
}

.search:focus-within {
  border-color: var(--accent);
  background: var(--bg);
}

.search-icon {
  color: var(--text-3);
  flex: none;
}

.search input {
  flex: 1;
  min-width: 0;
  height: 100%;
  border: none;
  background: transparent;
  font-size: 13.5px;
  outline: none;
}

.search input::placeholder {
  color: var(--text-3);
}

.search input::-webkit-search-cancel-button {
  display: none;
}

.search kbd {
  font-family: var(--font-sans);
  font-size: 11px;
  color: var(--text-3);
  border: 1px solid var(--border);
  border-radius: 5px;
  padding: 1px 5px;
  white-space: nowrap;
}

.search-clear {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 22px;
  height: 22px;
  border-radius: 6px;
  color: var(--text-3);
  flex: none;
}

.search-clear:hover {
  background: var(--panel-hover);
  color: var(--text);
}

.list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overflow-x: hidden;
  padding: 2px 0 8px;
  margin: 0 -2px;
}

.group-label {
  padding: 14px 10px 6px;
  font-size: 12px;
  font-weight: 600;
  letter-spacing: 0.03em;
  color: var(--text-3);
}

.group-label:first-child {
  padding-top: 6px;
}

.empty-hint {
  padding: 4px 10px 8px;
  font-size: 12.5px;
  line-height: 1.6;
  color: var(--text-3);
}

.conv-row {
  position: relative;
  display: flex;
  align-items: center;
  border-radius: 9px;
  margin: 1px 0;
  transition: background-color 0.14s var(--ease);
}

.conv-row:hover {
  background: var(--panel-hover);
}

.conv-row.active {
  background: var(--panel);
  box-shadow: inset 0 0 0 1px var(--border);
}

.conv-row.active .conv-title {
  color: var(--accent);
  font-weight: 600;
}

.conv-main {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  height: 36px;
  padding: 0 8px 0 10px;
  font-size: 13.5px;
  text-align: left;
  color: var(--text);
  border-radius: 9px;
}

.conv-title {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.pin-flag {
  color: var(--text-3);
  flex: none;
  transform: rotate(35deg);
}

.live-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--accent);
  flex: none;
  box-shadow: 0 0 0 3px var(--accent-soft);
  animation: pulse 1.3s ease-in-out infinite;
}

@keyframes pulse {
  50% {
    opacity: 0.35;
  }
}

.conv-actions {
  display: none;
  align-items: center;
  gap: 0;
  padding-right: 4px;
}

.conv-row:hover .conv-actions,
.conv-row:focus-within .conv-actions {
  display: flex;
}

.row-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  border-radius: 7px;
  color: var(--text-3);
}

.row-btn:hover {
  background: var(--panel-2);
  color: var(--text);
}

.conv-actions :deep(.icon-btn) {
  width: 28px;
  height: 28px;
  border-radius: 7px;
}

.sidebar-foot {
  border-top: 1px solid var(--border);
  padding-top: 10px;
}

.foot-btn {
  width: 100%;
  justify-content: flex-start;
  height: 38px;
  font-size: 14px;
  color: var(--text-2);
}
</style>
