<script setup lang="ts">
import { invoke } from '@/lib/bridge'
import { textAttachment } from '@/lib/chatExtras'
import { toast, askPrompt, handleError } from '@/stores/app'
import { Send, Square } from '@lucide/vue'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { formatNumber } from '@/lib/format'
import {
  activeConversation,
  activeModel,
  generatingActive,
  generatingElsewhere,
  openSettings,
  providerById,
  queueDraft,
  sendMessage,
  state,
  stopGeneration,
} from '@/stores/app'

const text = ref('')
const textarea = ref<HTMLTextAreaElement | null>(null)
const composing = ref(false)

const activeProvider = computed(() => providerById(activeModel.value?.provider_id))
const photo=ref<{name:string;src:string}|null>(null)
const picker=ref<HTMLInputElement|null>(null)
const thinking=ref(true)
const busy=ref(false)
const official=computed(()=>activeProvider.value?.preset==='deepseek' && /^https:\/\/api\.deepseek\.com(\/|$)/i.test(activeProvider.value.base_url))
const canThink=computed(()=>official.value && ['deepseek-flash','deepseek-v4-pro'].includes(activeModel.value?.model_id??''))
const context=computed(()=>JSON.stringify([state.activeId, activeModel.value?.provider_id,activeModel.value?.model_id]))
watch(context,()=>{photo.value=null})
function append(data:string){
  if(text.value.length+data.length+2>200000) throw Error('消息总长度不能超过 20 万字符')
  text.value+=(text.value?'\n\n':'')+data
  void nextTick(onInput)
}
async function loadFile(file?:File){
  if(!file||busy.value)return
  const target=context.value
  busy.value=true
  try{
    if(['image/png','image/jpeg','image/webp'].includes(file.type)){
      if(file.size>4194304)throw Error('图片请控制在 4 MB 内')
      const src=await new Promise<string>((ok,fail)=>{
        const reader=new FileReader()
        reader.onload=()=>ok(String(reader.result))
        reader.onerror=()=>fail(Error('图片读取失败'))
        reader.readAsDataURL(file)
      })
      if(target===context.value)photo.value={name:file.name,src}
    }else{
      if(file.size>400000)throw Error('文本文件请控制在 400 KB 内')
      const data=new TextDecoder('utf-8',{fatal:true}).decode(await file.arrayBuffer())
      if(target===context.value)append(textAttachment(file.name,data))
    }
  }catch(e){toast('error',e instanceof Error?e.message:'无法读取文件')}
  finally{busy.value=false}
}
function paste(e:ClipboardEvent){
  const file=e.clipboardData?.files[0]
  if(file){e.preventDefault();void loadFile(file)}
}
async function search(){
  const id=activeProvider.value?.id
  const target=context.value
  const query=await askPrompt({title:'联网搜索',body:'仅将关键词发送到 DeepSeek 搜索，按次计费。结果将加入草稿，确认后再发送给模型。',label:'关键词',confirmLabel:'付费搜索'})
  if(!id||!query?.trim()||target!==context.value||busy.value)return
  busy.value=true
  try{
    const result=await invoke<string>('web_search',{id,query})
    if(target===context.value)append(result)
    else toast('info','对话已切换，未插入搜索结果')
  }catch(e){handleError(e,'搜索失败')}
  finally{busy.value=false}
}
const keyMissing = computed(() => Boolean(activeProvider.value && !activeProvider.value.key_configured))
const hasModel = computed(() => Boolean(activeModel.value?.provider_id && activeModel.value?.model_id))
const canSend = computed(() => !busy.value && (!!photo.value || text.value.trim().length > 0) && hasModel.value && !keyMissing.value)
const charCount = computed(() => text.value.length)

const placeholder = computed(() => {
  if (generatingActive.value) return '正在生成回复，点击右侧按钮可停止…'
  if (generatingElsewhere.value) return '另一个对话正在生成，完成或停止后可继续发送'
  if (!state.providers.length) return '请先添加服务商'
  if (keyMissing.value) return '该服务商尚未配置 API Key'
  if (!hasModel.value) return '请先选择模型'
  return '给 YuAI 发消息…'
})

const sendTitle = computed(() => {
  if (generatingElsewhere.value) return '另一个对话正在生成'
  if (keyMissing.value) return '请先配置 API Key'
  if (!text.value.trim() && !photo.value) return '请输入消息内容'
  return '发送消息（Enter）'
})

function resize() {
  const el = textarea.value
  if (!el) return
  el.style.height = 'auto'
  const style = window.getComputedStyle(el)
  const lineHeight = Number.parseFloat(style.lineHeight) || 27
  const padding = (Number.parseFloat(style.paddingTop) || 0) + (Number.parseFloat(style.paddingBottom) || 0)
  const maxHeight = lineHeight * 8 + padding
  const next = Math.min(el.scrollHeight, maxHeight)
  el.style.height = `${next}px`
  el.style.overflowY = el.scrollHeight > maxHeight + 1 ? 'auto' : 'hidden'
}

function onInput() {
  resize()
  if (state.activeId) queueDraft(state.activeId, text.value)
}

function onCompositionStart() {
  composing.value = true
}

function onCompositionEnd() {
  composing.value = false
  resize()
}

function onKeydown(event: KeyboardEvent) {
  if (event.key !== 'Enter') return
  if (event.shiftKey) return
  // 中文输入法组词或确认候选时（isComposing / keyCode 229）不发送
  if (composing.value || event.isComposing || event.keyCode === 229) return
  event.preventDefault()
  void submit()
}

async function submit() {
  if (generatingActive.value || generatingElsewhere.value) return
  if (keyMissing.value) {
    openSettings('providers')
    return
  }
  if(busy.value)return
  const original=text.value
  const file=photo.value
  const value=file?(original.trim()||'请分析图片')+'\n[图片：'+file.name+'，仅本次发送]':original.trim()
  if (!value) return
  text.value = ''
  await nextTick()
  resize()
  await sendMessage(value,{image:file?.src,thinking:canThink.value?thinking.value:undefined})
  if(state.generating && photo.value===file)photo.value=null
  if (!state.generating && state.activeId) {
    // 发送失败时把内容还给输入框，避免用户丢失草稿
    text.value = original
    await nextTick()
    resize()
    queueDraft(state.activeId, original)
  }
}

watch(
  () => state.activeId,
  async () => {
    await nextTick()
    const conversation = activeConversation.value
    text.value = conversation?.draft ?? ''
    resize()
  },
  { immediate: true },
)

function focusComposer() {
  textarea.value?.focus()
}

function onFillDraft(event: Event) {
  const detail = (event as CustomEvent<string>).detail
  if (typeof detail === 'string') {
    text.value = detail
    void nextTick(resize)
  }
}

onMounted(() => {
  resize()
  window.addEventListener('yuai:focus-composer', focusComposer)
  window.addEventListener('yuai:fill-draft', onFillDraft)
})

onBeforeUnmount(() => {
  window.removeEventListener('yuai:focus-composer', focusComposer)
  window.removeEventListener('yuai:fill-draft', onFillDraft)
})
</script>

<template>
  <section class="composer-wrap" aria-label="消息输入区">
    <div class="composer" :class="{ focused: false }">
      <div class="tools">
        <input ref="picker" type="file" hidden accept=".txt,.md,.csv,.json,.log,.ts,.js,.py,.rs,.html,.css,.yaml,.yml,.xml,.sql,.toml,image/png,image/jpeg,image/webp" @change="loadFile(picker?.files?.[0]); if(picker) picker.value=''">
        <button class="link-btn" :disabled="busy" @click="picker?.click()">＋ 图片 / 文本</button>
        <button v-if="official" :disabled="busy" class="link-btn" @click="search">联网搜索</button>
        <label v-if="canThink"><input v-model="thinking" type="checkbox"> 深度思考</label>
        <span v-if="busy">处理中…</span>
        <button v-if="photo" class="link-btn" @click="photo=null"><img :src="photo.src" alt="附件" width="32" height="32"> 移除图片 ×</button>
      </div>
      <small v-if="photo">仅本轮发送给当前服务商，需支持看图。重新生成时请重新附图。</small>
      <textarea @paste="paste"
        ref="textarea"
        v-model="text"
        class="composer-input"
        rows="1"
        :placeholder="placeholder"
        :disabled="generatingElsewhere"
        aria-label="输入消息"
        spellcheck="false"
        @input="onInput"
        @keydown="onKeydown"
        @compositionstart="onCompositionStart"
        @compositionend="onCompositionEnd"
      />
      <div class="composer-bar">
        <div class="composer-hints">
          <template v-if="generatingElsewhere">
            <span class="hint-warn">另一个对话正在生成，完成或停止后可继续发送</span>
          </template>
          <template v-else-if="keyMissing">
            <span class="hint-warn">「{{ activeProvider?.name }}」尚未配置 API Key</span>
            <button type="button" class="inline-link" @click="openSettings('providers')">去配置</button>
          </template>
          <template v-else>
            <span><kbd>Enter</kbd> 发送</span>
            <span class="sep">·</span>
            <span><kbd>Shift</kbd> + <kbd>Enter</kbd> 换行</span>
            <template v-if="state.settings.context_rounds > 0">
              <span class="sep">·</span>
              <span>仅携带最近 {{ state.settings.context_rounds }} 轮上下文</span>
            </template>
          </template>
        </div>
        <div class="composer-actions">
          <span v-if="charCount > 0" class="char-count" :class="{ warn: charCount > 8000 }">
            {{ formatNumber(charCount) }}
          </span>
          <button
            v-if="generatingActive"
            type="button"
            class="send-btn stop"
            title="停止生成（保留已生成内容）"
            aria-label="停止生成"
            @click="stopGeneration"
          >
            <Square :size="15" fill="currentColor" />
          </button>
          <button
            v-else
            type="button"
            class="send-btn"
            :disabled="!canSend || generatingElsewhere"
            :title="sendTitle"
            aria-label="发送消息"
            @click="submit"
          >
            <Send :size="17" />
          </button>
        </div>
      </div>
    </div>
    <p class="composer-foot">聊天记录保存在本机 SQLite；发送时正文与所选上下文会传给当前服务商。</p>
  </section>
</template>

<style scoped>
.tools{display:flex;align-items:center;flex-wrap:wrap;gap:14px;padding:6px 4px;font-size:13px;color:var(--text-2)}.tools img{object-fit:cover;border-radius:6px} .tools label{cursor:pointer} small{color:var(--text-2)}
.composer-wrap {
  flex: none;
  width: 100%;
  padding: 6px 24px 14px;
  background: linear-gradient(to top, var(--bg) 72%, transparent);
}

.composer {
  width: min(var(--content-max), 100%);
  margin: 0 auto;
  border-radius: 16px;
  border: 1px solid var(--border);
  background: var(--panel);
  padding: 8px 10px 8px 14px;
  transition: border-color 0.16s var(--ease), box-shadow 0.16s var(--ease);
  box-shadow: var(--shadow-soft);
}

.composer:focus-within {
  border-color: var(--accent-border);
  box-shadow: 0 0 0 3px var(--accent-soft), var(--shadow-soft);
}

.composer-input {
  display: block;
  width: 100%;
  min-height: 27px;
  max-height: 230px;
  padding: 4px 0;
  border: none;
  outline: none;
  resize: none;
  background: transparent;
  font-size: 16px;
  line-height: 1.7;
  color: var(--text);
  overflow-y: hidden;
}

.composer-input::placeholder {
  color: var(--text-3);
}

.composer-input:disabled {
  cursor: not-allowed;
}

.composer-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-top: 2px;
  padding-left: 0;
}

.composer-hints {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
  font-size: 12px;
  color: var(--text-3);
  line-height: 1.6;
  min-width: 0;
}

.composer-hints kbd {
  font-family: var(--font-sans);
  font-size: 11px;
  border: 1px solid var(--border);
  border-radius: 5px;
  padding: 0 4px;
  background: var(--panel-2);
  color: var(--text-2);
}

.sep {
  opacity: 0.6;
}

.hint-warn {
  color: var(--warn);
}

.inline-link {
  color: var(--accent);
  font-size: 12px;
  text-decoration: underline;
  text-underline-offset: 2px;
}

.composer-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: none;
}

.char-count {
  font-size: 12px;
  color: var(--text-3);
  font-variant-numeric: tabular-nums;
}

.char-count.warn {
  color: var(--warn);
}

.send-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 36px;
  height: 36px;
  border-radius: 11px;
  background: var(--accent);
  color: var(--accent-ink);
  transition: background-color 0.16s var(--ease), transform 0.16s var(--ease), opacity 0.16s var(--ease);
}

.send-btn:hover:not(:disabled) {
  background: var(--accent-strong);
}

.send-btn:active:not(:disabled) {
  transform: translateY(1px);
}

.send-btn:disabled {
  opacity: 0.4;
}

.send-btn.stop {
  background: var(--panel-2);
  color: var(--text);
  border: 1px solid var(--border-strong);
}

.send-btn.stop:hover {
  background: var(--panel-hover);
}

.composer-foot {
  width: min(var(--content-max), 100%);
  margin: 8px auto 0;
  text-align: center;
  font-size: 11.5px;
  color: var(--text-3);
  line-height: 1.5;
}

@media (max-width: 640px) {
  .composer-wrap {
    padding: 6px 12px 10px;
  }

  .composer-foot {
    display: none;
  }
}
</style>
