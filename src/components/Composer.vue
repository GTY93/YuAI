<script setup lang="ts">
import { invoke } from '@/lib/bridge'
import { extract } from '@/lib/documents'
import { toast, askPrompt, handleError } from '@/stores/app'
import { ArrowUp, Square, Globe, Brain, Plus } from '@lucide/vue'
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
const photos=ref<{name:string;src:string;size:number}[]>([])
const menu=ref(false)
const zoom=ref('')
const fileTypes=ref('')
function choose(images:boolean){
 menu.value=false
 fileTypes.value=images?'image/png,image/jpeg,image/webp':'.docx,.xlsx,.pdf,.txt,.md,.csv,.json,.log,.ts,.js,.py,.rs,.html,.css,.yaml,.yml,.xml,.sql,.toml'
 void nextTick(()=>picker.value?.click())
}
const picker=ref<HTMLInputElement|null>(null)
const thinking=ref(true)
const busy=ref(false)
const official=computed(()=>activeProvider.value?.preset==='deepseek' && /^https:\/\/api\.deepseek\.com(\/|$)/i.test(activeProvider.value.base_url))
const canThink=computed(()=>official.value && ['deepseek-flash','deepseek-v4-pro'].includes(activeModel.value?.model_id??''))
const context=computed(()=>JSON.stringify([state.activeId, activeModel.value?.provider_id,activeModel.value?.model_id]))
watch(context,()=>{photos.value=[];zoom.value="";menu.value=false})
function append(data:string){
  if(text.value.length+data.length+2>200000) throw Error('消息总长度不能超过 20 万字符')
  text.value+=(text.value?'\n\n':'')+data
  void nextTick(onInput)
}
async function loadFiles(list?:FileList|null){
 const files=Array.from(list??[])
 if(picker.value)picker.value.value=''
 if(!files.length||busy.value)return
 const initial=context.value
 for(const file of files){
 if(initial!==context.value)break
 await loadFile(file)
 }
}
async function loadFile(file?:File){
  if(!file||busy.value)return
  const target=context.value
  busy.value=true
  try{
    if(['image/png','image/jpeg','image/webp'].includes(file.type)){
      if(photos.value.length>=4||photos.value.reduce((a,b)=>a+b.size,file.size)>8388608)throw Error('最多 4 张图片，共 8 MiB')
      if(file.size>4194304)throw Error('图片请控制在 4 MB 内')
      const src=await new Promise<string>((ok,fail)=>{
        const reader=new FileReader()
        reader.onload=()=>ok(String(reader.result))
        reader.onerror=()=>fail(Error('图片读取失败'))
        reader.readAsDataURL(file)
      })
      if(target===context.value)photos.value.push({name:file.name,src,size:file.size})
    }else{
      const data=await extract(file)
      if(target===context.value)append(data)
    }
  }catch(e){toast('error',e instanceof Error?e.message:'无法读取文件')}
  finally{busy.value=false}
}
function paste(e:ClipboardEvent){
  const file=e.clipboardData?.files
  if(file?.length){e.preventDefault();void loadFiles(file)}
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
const canSend = computed(() => !busy.value && (!!photos.value.length || text.value.trim().length > 0) && hasModel.value && !keyMissing.value)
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
  if (!text.value.trim() && !photos.value.length) return '请输入消息内容'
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
  const files=photos.value
  const initial=context.value
  const value=files.length?(original.trim()||'请分析图片')+'\n[图片：'+files.map(x=>x.name).join('、')+'，仅本次发送]':original.trim()
  if (!value) return
  text.value = ''
  await nextTick()
  resize()
  await sendMessage(value,{images:files.map(f=>f.src),thinking:canThink.value?thinking.value:undefined})
  if(initial!==context.value)return
  if(state.generating)photos.value=[]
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
  <section @dragover.prevent @drop.prevent="loadFiles($event.dataTransfer?.files)" class="composer-wrap" aria-label="消息输入区">
    <div class="composer" :class="{ focused: false }">
      <input ref="picker" multiple hidden type="file" :accept="fileTypes" @change="loadFiles(picker?.files)">
      <div v-if="photos.length" class="tools">
        <div v-for="(file,i) in photos" :key="i"><button @click="zoom=file.src" :title="file.name"><img :src="file.src" :alt="file.name" style="width:54px;height:54px"></button><button title="移除图片" @click="photos.splice(i,1)">×</button></div>
        <small>仅本轮发送 · 请确认模型支持 image_url，重试需重新附图</small>
      </div>
      <Teleport to="body"><button class="zoom" v-if="zoom" @click="zoom=''" @keydown.esc="zoom=''" title="关闭预览"><img :src="zoom" alt="预览"></button></Teleport>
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
        <div class="toolrow" @keydown.esc="menu=false" @focusout="!($event.currentTarget as HTMLElement).contains($event.relatedTarget as Node) && (menu=false)">
          <button class="mode add" title="添加附件" :disabled="busy" @click="menu=!menu"><Plus :size="19"/></button>
          <div v-if="menu" class="attach">
            <button @click="choose(true)">添加图片 · 最多 4 张</button>
            <button @click="choose(false)">提取文档或文本 · PDF / DOCX / XLSX</button>
          </div>
          <button class="mode" v-if="official" :disabled="busy" @click="search"><Globe :size="15"/>联网搜索</button>
          <button class="mode" v-if="canThink" :aria-pressed="thinking" :class="{on:thinking}" @click="thinking=!thinking"><Brain :size="15"/>深度思考</button>
          <small v-if="busy">处理中…</small>
          <button v-if="keyMissing" class="inline-link" @click="openSettings('providers')">配置密钥</button>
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
            <ArrowUp :size="17" />
          </button>
        </div>
      </div>
    </div>
    <p class="composer-foot">{{state.scratch?'临时对话不写入聊天历史，消息仍会发给服务商。':'Enter 发送 · Shift + Enter 换行 · 消息和上下文将发给当前服务商'}}</p>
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
