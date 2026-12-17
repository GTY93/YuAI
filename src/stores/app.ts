// 应用状态与动作：界面只调用这里，所有持久化与网络都经 bridge 交给 Rust。

import { computed, reactive } from 'vue'
import { invoke, listenChat, pickOpenPath, pickSavePath } from '@/lib/bridge'
import type {
  AppErrorPayload,
  AppSettings,
  BackupInfo,
  Bootstrap,
  ChatEvent,
  ConnectionCheck,
  Conversation,
  ConversationDetail,
  DataInfo,
  InferenceCheck,
  Message,
  ModelRef,
  NetworkInput,
  NetworkSettings,
  Provider,
  ProviderInput,
  RestoreOutcome,
  SendOutcome,
  SendInput,
} from '@/lib/types'

export type SettingsTab = 'providers' | 'chat' | 'appearance' | 'network' | 'data' | 'about'

export interface ToastItem {
  id: number
  kind: 'info' | 'success' | 'error'
  text: string
  detail?: string
}

export interface DialogButton {
  label: string
  value: string
  kind?: 'primary' | 'danger' | 'ghost'
}

export interface AskState {
  mode: 'confirm' | 'prompt'
  title: string
  body?: string
  detail?: string
  buttons?: DialogButton[]
  label?: string
  value?: string
  placeholder?: string
  multiline?: boolean
  confirmLabel?: string
  resolve: (value: string | null) => void
}

export interface GeneratingState {
  requestId: string
  conversationId: string
  messageId: string
  versionId: string
}

const defaultSettings = (): AppSettings => ({
  theme: 'system',
  context_rounds: 0,
  streaming: true,
  show_reasoning: true,
  load_remote_images: false,
  update_endpoint: 'https://api.github.com/repos/GTY93/YuAI/releases',
  last_model: null,
})

const defaultNetwork = (): NetworkSettings => ({ mode: 'direct', host: '', port: 7890, username: '', has_password: false })

export const state = reactive({
  ready: false,
  bootError: '',
  version: '',
  signatureStatus: '',
  appDataDir: '',
  settings: defaultSettings(),
  network: defaultNetwork(),
  providers: [] as Provider[],
  conversations: [] as Conversation[],
  scratch:null as Conversation|null,
  activeId: null as string | null,
  messagesByConv: {} as Record<string, Message[]>,
  loaded: {} as Record<string, boolean>,
  generating: null as GeneratingState | null,
  selection: null as ModelRef | null,
  searchQuery: '',
  searchResults: null as Conversation[] | null,
  searching: false,
  settingsOpen: false,
  settingsTab: 'providers' as SettingsTab,
  usageOpen: false,
  dataInfo: null as DataInfo | null,
  dialog: null as AskState | null,
  toasts: [] as ToastItem[],
  sidebarDrawerOpen: false,
  sidebarCollapsed: false,
  narrow: false,
})

let toastSeq = 0
let eventsBound = false
let draftTimer: number | null = null
let pendingDraft: { id: string; text: string } | null = null
let searchTimer: number | null = null

export const activeConversation = computed(() => state.scratch ?? state.conversations.find((c) => c.id === state.activeId) ?? null)
export const activeMessages = computed(() => (state.activeId ? state.messagesByConv[state.activeId] ?? [] : []))
export const activeModel = computed<ModelRef | null>(() => {
  const conv = activeConversation.value
  if (conv?.provider_id && conv.model_id) return { provider_id: conv.provider_id, model_id: conv.model_id }
  return state.selection
})
export const generatingActive = computed(() => Boolean(state.generating && state.generating.conversationId === state.activeId))
export const generatingElsewhere = computed(() => Boolean(state.generating && state.generating.conversationId !== state.activeId))
export const pinnedConversations = computed(() => state.conversations.filter((c) => c.pinned))
export const unpinnedConversations = computed(() => state.conversations.filter((c) => !c.pinned))

export function providerById(id?: string | null): Provider | undefined {
  if (!id) return undefined
  return state.providers.find((p) => p.id === id)
}

export function providerLabel(id?: string | null): string {
  return providerById(id)?.name ?? '未知服务商'
}

export function modelLabel(ref: ModelRef | null): string {
  if (!ref) return '未选择模型'
  const provider = providerById(ref.provider_id)
  return `${provider?.name ?? '未知服务商'} · ${ref.model_id}`
}

// ---------------------------------------------------------------- toasts/dialogs

export function toast(kind: ToastItem['kind'], text: string, detail?: string) {
  const item: ToastItem = { id: ++toastSeq, kind, text, detail }
  state.toasts.push(item)
  const ttl = kind === 'error' ? 7000 : 3600
  window.setTimeout(() => {
    const index = state.toasts.findIndex((t) => t.id === item.id)
    if (index >= 0) state.toasts.splice(index, 1)
  }, ttl)
}

export function dismissToast(id: number) {
  const index = state.toasts.findIndex((t) => t.id === id)
  if (index >= 0) state.toasts.splice(index, 1)
}

export function errorInfo(error: unknown): { message: string; hint?: string } {
  if (error && typeof error === 'object') {
    const payload = error as Partial<AppErrorPayload> & { message?: string }
    if (typeof payload.message === 'string') {
      return { message: payload.message, hint: payload.hint ?? undefined }
    }
  }
  if (typeof error === 'string') return { message: error }
  return { message: '操作失败，请稍后重试。' }
}

export function handleError(error: unknown, fallback: string) {
  const info = errorInfo(error)
  toast('error', info.message || fallback, info.hint)
}

export function askConfirm(options: {
  title: string
  body?: string
  detail?: string
  buttons: DialogButton[]
}): Promise<string | null> {
  return new Promise((resolve) => {
    state.dialog = { mode: 'confirm', ...options, resolve }
  })
}

export function askPrompt(options: {
  title: string
  body?: string
  label?: string
  value?: string
  placeholder?: string
  multiline?: boolean
  confirmLabel?: string
}): Promise<string | null> {
  return new Promise((resolve) => {
    state.dialog = { mode: 'prompt', ...options, resolve }
  })
}

export function resolveDialog(value: string | null) {
  const dialog = state.dialog
  if (!dialog) return
  state.dialog = null
  dialog.resolve(value)
}

// --------------------------------------------------------------------- theme

let mediaQuery: MediaQueryList | null = null

export function applyTheme() {
  const mode = state.settings.theme
  const prefersDark = mediaQuery ? mediaQuery.matches : true
  const resolved = mode === 'system' ? (prefersDark ? 'dark' : 'light') : mode
  document.documentElement.dataset.theme = resolved
  document.documentElement.style.colorScheme = resolved
}

// ------------------------------------------------------------------- bootstrap

export async function bootstrap() {
  try {
    const data = await invoke<Bootstrap>('bootstrap')
    state.settings = data.settings
    state.network = data.network
    state.providers = data.providers
    state.conversations = sortConversations(data.conversations)
    state.dataInfo = data.data
    state.version = data.version
    state.signatureStatus = data.signature_status
    state.appDataDir = data.app_data_dir
    const lastModel = data.settings.last_model
    if (lastModel && data.providers.some((p) => p.id === lastModel.provider_id)) {
      state.selection = lastModel
    } else {
      const first = data.providers[0]
      state.selection = first ? { provider_id: first.id, model_id: first.model_id } : null
    }
    state.scratch=null
    state.activeId = null
    state.messagesByConv = {}
    state.loaded = {}
    state.generating = null
    applyTheme()
    if (!eventsBound) {
      eventsBound = true
      void listenChat(handleChatEvent)
    }
    const firstConversation = state.conversations[0]
    if (firstConversation) {
      await selectConversation(firstConversation.id)
    }
    state.ready = true
  } catch (error) {
    state.bootError = errorInfo(error).message
    state.ready = true
  }
}

function sortConversations(list: Conversation[]): Conversation[] {
  return [...list].sort((a, b) => {
    if (a.pinned !== b.pinned) return Number(b.pinned) - Number(a.pinned)
    return b.updated_at.localeCompare(a.updated_at)
  })
}

export function upsertConversation(conversation: Conversation) {
  if(conversation.id.startsWith('temp:')){
    if(state.scratch?.id===conversation.id)state.scratch=conversation
    return
  }
  const index = state.conversations.findIndex((c) => c.id === conversation.id)
  if (index >= 0) state.conversations.splice(index, 1, conversation)
  else state.conversations.push(conversation)
  state.conversations = sortConversations(state.conversations)
  if (state.searchResults) {
    const resultIndex = state.searchResults.findIndex((c) => c.id === conversation.id)
    if (resultIndex >= 0) state.searchResults.splice(resultIndex, 1, conversation)
  }
}

function upsertProvider(provider: Provider) {
  const index = state.providers.findIndex((p) => p.id === provider.id)
  if (index >= 0) state.providers.splice(index, 1, provider)
  else state.providers.push(provider)
}

// ---------------------------------------------------------------- conversations

export async function selectConversation(id: string) {
  if(state.scratch && !(await leaveScratch()))return
  if (state.activeId === id) {
    state.sidebarDrawerOpen = false
    return
  }
  void flushDraft()
  state.activeId = id
  state.sidebarDrawerOpen = false
  if (!state.loaded[id]) {
    try {
      const detail = await invoke<ConversationDetail>('get_conversation', { id })
      state.messagesByConv[id] = detail.messages
      state.loaded[id] = true
      upsertConversation(detail.conversation)
    } catch (error) {
      handleError(error, '打开对话失败')
      return
    }
  }
  const conversation = state.conversations.find((c) => c.id === id)
  if (conversation?.provider_id && conversation.model_id) {
    state.selection = { provider_id: conversation.provider_id, model_id: conversation.model_id }
  }
}

export async function createConversation(selection?: ModelRef | null): Promise<Conversation | null> {
  const ref = selection ?? state.selection
  try {
    const conversation = await invoke<Conversation>('create_conversation', {
      providerId: ref?.provider_id ?? null,
      modelId: ref?.model_id ?? null,
    })
    upsertConversation(conversation)
    state.messagesByConv[conversation.id] = []
    state.loaded[conversation.id] = true
    state.activeId = conversation.id
    state.sidebarDrawerOpen = false
    state.searchQuery = ''
    state.searchResults = null
    if (ref) state.selection = ref
    return conversation
  } catch (error) {
    handleError(error, '新建对话失败')
    return null
  }
}

async function leaveScratch(){
  const chat=state.scratch
  if(!chat)return true
  if(state.generating)return false
  if(await askConfirm({title:'退出临时对话？',body:'本次消息和草稿将被清除。',buttons:[{label:'退出并清除',value:'yes',kind:'danger'},{label:'取消',value:'no'}]})!=='yes')return false
  try{
    await invoke('scratch_chat',{start:false})
    delete state.messagesByConv[chat.id]
    delete state.loaded[chat.id]
    state.activeId=null
    state.scratch=null
    return true
  }catch(e){handleError(e,'退出失败');return false}
}
export async function toggleScratch(){
  if(state.generating)return
  if(state.scratch)return newConversation()
  try{
    await flushDraft()
    const c=await invoke<Conversation>('scratch_chat',{start:true})
    state.messagesByConv[c.id]=[]
    state.loaded[c.id]=true
    state.scratch=c
    state.activeId=c.id
  }catch(e){handleError(e,'无法开启临时对话')}
}
export async function branchMessage(mid:string,edit=false){
  if(state.scratch||state.generating)return
  try{
    const c=await invoke<Conversation>('fork_chat',{id:state.activeId,mid,edit})
    upsertConversation(c)
    await selectConversation(c.id)
    window.dispatchEvent(new Event('yuai:focus-composer'))
  }catch(e){handleError(e,'无法创建分支')}
}
export async function removeTurn(mid:string){
  const id=state.activeId
  if(!id||state.generating)return
  if(await askConfirm({title:'删除消息？',body:'删除提问会同时删除紧随的回答及其所有版本。后续消息保留，历史用量统计会变化。',buttons:[{label:'删除',value:'yes',kind:'danger'},{label:'取消',value:'no'}]})!=='yes')return
  try{state.messagesByConv[id]=await invoke<Message[]>('remove_turn',{id,mid})}
  catch(e){handleError(e,'删除失败')}
}
export async function newConversation() {
  if(state.scratch && !(await leaveScratch()))return
  const current = activeConversation.value
  if (current && (state.messagesByConv[current.id]?.length ?? 0) === 0) {
    state.sidebarDrawerOpen = false
    return
  }
  await createConversation(state.selection)
}

export async function renameConversation(id: string, currentTitle: string) {
  const title = await askPrompt({
    title: '重命名对话',
    label: '对话标题',
    value: currentTitle,
    placeholder: '输入新的标题',
    confirmLabel: '保存',
  })
  if (title == null) return
  const trimmed = title.trim()
  if (!trimmed) {
    toast('error', '标题不能为空')
    return
  }
  try {
    const conversation = await invoke<Conversation>('rename_conversation', { id, title: trimmed })
    upsertConversation(conversation)
  } catch (error) {
    handleError(error, '重命名失败')
  }
}

export async function togglePin(conversation: Conversation) {
  try {
    const updated = await invoke<Conversation>('pin_conversation', { id: conversation.id, pinned: !conversation.pinned })
    upsertConversation(updated)
    toast('info', updated.pinned ? '已置顶' : '已取消置顶')
  } catch (error) {
    handleError(error, '操作失败')
  }
}

export async function deleteConversation(conversation: Conversation) {
  const choice = await askConfirm({
    title: '删除对话',
    body: `确定删除「${conversation.title}」吗？该对话的消息、版本与草稿会一并从本机删除，且无法恢复。`,
    buttons: [
      { label: '删除', value: 'delete', kind: 'danger' },
      { label: '取消', value: 'cancel', kind: 'ghost' },
    ],
  })
  if (choice !== 'delete') return
  try {
    await invoke('delete_conversation', { id: conversation.id })
    window.dispatchEvent(new CustomEvent('yuai:remove-label',{detail:conversation.id}))
    state.conversations = state.conversations.filter((c) => c.id !== conversation.id)
    delete state.messagesByConv[conversation.id]
    delete state.loaded[conversation.id]
    if (state.searchResults) state.searchResults = state.searchResults.filter((c) => c.id !== conversation.id)
    if (state.activeId === conversation.id) {
      state.scratch=null
    state.activeId = null
      const next = state.conversations[0]
      if (next) await selectConversation(next.id)
    }
    toast('success', '对话已删除')
  } catch (error) {
    handleError(error, '删除失败')
  }
}

export async function editSystemPrompt(conversation: Conversation) {
  const prompt = await askPrompt({
    title: '系统提示词',
    body: '仅对当前对话生效，会作为 system 消息随每次请求发送给服务商。留空表示不使用。',
    label: '系统提示词',
    value: conversation.system_prompt,
    placeholder: '例如：你是一名严谨的技术编辑，回答尽量给出可验证的步骤。',
    multiline: true,
    confirmLabel: '保存',
  })
  if (prompt == null) return
  try {
    const updated = await invoke<Conversation>('set_system_prompt', { id: conversation.id, prompt })
    upsertConversation(updated)
    toast('success', '系统提示词已保存')
  } catch (error) {
    handleError(error, '保存失败')
  }
}

export async function exportConversation(conversation: Conversation) {
  const safeTitle = conversation.title.replace(/[\\/:*?"<>|]/g, '_').slice(0, 40) || '对话'
  const path = await pickSavePath(`${safeTitle}.md`, [{ name: 'Markdown 文档', extensions: ['md'] }])
  if (!path) return
  try {
    const saved = await invoke<string>('export_conversation', { id: conversation.id, path })
    toast('success', '已导出 Markdown', saved)
  } catch (error) {
    handleError(error, '导出失败')
  }
}

export async function searchConversations(query: string) {
  state.searchQuery = query
  if (searchTimer) window.clearTimeout(searchTimer)
  const needle = query.trim()
  if (!needle) {
    state.searchResults = null
    state.searching = false
    return
  }
  state.searching = true
  searchTimer = window.setTimeout(async () => {
    try {
      state.searchResults = await invoke<Conversation[]>('search_conversations', { query: needle })
    } catch (error) {
      handleError(error, '搜索失败')
    } finally {
      state.searching = false
    }
  }, 180)
}

// ----------------------------------------------------------------------- drafts

export function queueDraft(id: string, text: string) {
  if(id.startsWith('temp:'))return
  const conversation = state.conversations.find((c) => c.id === id)
  if (conversation) conversation.draft = text
  pendingDraft = { id, text }
  if (draftTimer) window.clearTimeout(draftTimer)
  draftTimer = window.setTimeout(() => {
    void flushDraft()
  }, 420)
}

export async function flushDraft() {
  if (draftTimer) {
    window.clearTimeout(draftTimer)
    draftTimer = null
  }
  const pending = pendingDraft
  pendingDraft = null
  if (!pending) return
  try {
    await invoke('save_draft', { id: pending.id, draft: pending.text })
  } catch {
    // 草稿保存失败不打断输入
  }
}

// --------------------------------------------------------------------- chatting

function selectionOf(conversation: Conversation | null): ModelRef | null {
  if (conversation?.provider_id && conversation.model_id) {
    return { provider_id: conversation.provider_id, model_id: conversation.model_id }
  }
  return state.selection
}

async function persistLastModel(ref: ModelRef) {
  if (state.settings.last_model?.provider_id === ref.provider_id && state.settings.last_model?.model_id === ref.model_id) {
    return
  }
  state.settings.last_model = { ...ref }
  try {
    await invoke('save_settings', { settings: state.settings })
  } catch {
    // 记住上次选择失败不影响对话
  }
}

async function ensureProviderForConversation(conversation: Conversation, selection: ModelRef): Promise<'ok' | 'new' | 'cancelled'> {
  const hasMessages = (state.messagesByConv[conversation.id]?.length ?? 0) > 0
  const differentProvider = Boolean(conversation.provider_id && conversation.provider_id !== selection.provider_id)
  if (!hasMessages || !differentProvider) {
    if (conversation.provider_id !== selection.provider_id || conversation.model_id !== selection.model_id) {
      try {
        const updated = await invoke<Conversation>('set_conversation_provider', {
          id: conversation.id,
          providerId: selection.provider_id,
          modelId: selection.model_id,
        })
        upsertConversation(updated)
      } catch (error) {
        handleError(error, '切换模型失败')
        return 'cancelled'
      }
    }
    return 'ok'
  }
  if(state.scratch){toast("info","请退出临时对话后切换服务商");return "cancelled"}
  const targetName = providerById(selection.provider_id)?.name ?? '新的服务商'
  const currentName = providerById(conversation.provider_id)?.name ?? '当前服务商'
  const choice = await askConfirm({
    title: '切换服务商',
    body: `这段对话目前使用「${currentName}」。继续使用「${targetName}」时，后续消息可能附带当前对话的历史内容。`,
    detail: '历史记录仍保存在本机，只有随消息发送的上下文会传给新的服务商。',
    buttons: [
      { label: '新建空白对话', value: 'new', kind: 'primary' },
      { label: '携带历史继续', value: 'carry' },
      { label: '取消', value: 'cancel', kind: 'ghost' },
    ],
  })
  if (choice === 'new') {
    await createConversation(selection)
    return 'new'
  }
  if (choice === 'carry') {
    try {
      const updated = await invoke<Conversation>('set_conversation_provider', {
        id: conversation.id,
        providerId: selection.provider_id,
        modelId: selection.model_id,
      })
      upsertConversation(updated)
    } catch (error) {
      handleError(error, '切换服务商失败')
      return 'cancelled'
    }
    return 'ok'
  }
  return 'cancelled'
}

export async function selectModel(providerId: string, modelId: string) {
  const selection: ModelRef = { provider_id: providerId, model_id: modelId }
  const conversation = activeConversation.value
  if (conversation) {
    const result = await ensureProviderForConversation(conversation, selection)
    if (result === 'cancelled') return
  }
  state.selection = selection
  const provider = providerById(providerId)
  if (provider && provider.model_id !== modelId && !provider.models.includes(modelId)) {
    // 允许临时选择手填模型，但不改动服务商默认模型
  }
  await persistLastModel(selection)
}

function applySendOutcome(outcome: SendOutcome) {
  upsertConversation(outcome.conversation)
  const list = state.messagesByConv[outcome.conversation.id] ?? (state.messagesByConv[outcome.conversation.id] = [])
  const userMessage = outcome.user_message
  if (userMessage && !list.some((m) => m.id === userMessage.id)) list.push(userMessage)
  const index = list.findIndex((m) => m.id === outcome.assistant_message.id)
  if (index >= 0) list.splice(index, 1, outcome.assistant_message)
  else list.push(outcome.assistant_message)
  state.loaded[outcome.conversation.id] = true
}

export async function sendMessage(text?: string, options: { regenerateMessageId?: string; images?:string[]; thinking?:boolean } = {}) {
  if (state.generating) {
    toast('info', '正在生成中', '请先等待当前回复完成，或点击停止。')
    return
  }
  let conversation = activeConversation.value
  if (!conversation) {
    conversation = await createConversation(state.selection)
    if (!conversation) return
  }
  const selection = selectionOf(conversation)
  if (!selection) {
    toast('error', '还没有可用的模型', '请先添加服务商并填写模型 ID。')
    openSettings('providers')
    return
  }
  if (!options.regenerateMessageId) {
    const result = await ensureProviderForConversation(conversation, selection)
    if (result === 'cancelled') return
    if(state.activeId!==conversation.id)return
  }
  const input: SendInput = {
    images: options.images??[],  thinking: options.thinking,
    conversation_id: conversation.id,
    text: text ?? null,
    provider_id: selection.provider_id,
    model_id: selection.model_id,
    regenerate_message_id: options.regenerateMessageId ?? null,
  }
  try {
    const outcome = await invoke<SendOutcome>('send_message', { input })
    applySendOutcome(outcome)
    state.generating = {
      requestId: outcome.request_id,
      conversationId: outcome.conversation.id,
      messageId: outcome.assistant_message.id,
      versionId: outcome.assistant_message.active_version_id ?? '',
    }
    state.selection = selection
    void persistLastModel(selection)
    if (!options.regenerateMessageId) {
      queueDraft(conversation.id, '')
      void flushDraft()
    }
  } catch (error) {
    handleError(error, '发送失败')
  }
}

export async function regenerate(messageId: string) {
  await sendMessage(undefined, { regenerateMessageId: messageId })
}

export async function stopGeneration() {
  const generating = state.generating
  if (!generating) return
  state.generating = null
  const message = state.messagesByConv[generating.conversationId]?.find((m) => m.id === generating.messageId)
  const version = message?.versions.find((v) => v.id === generating.versionId)
  if (version && version.status === 'streaming') version.status = 'stopped'
  try {
    await invoke('stop_generation', { requestId: generating.requestId })
  } catch (error) {
    handleError(error, '停止失败')
  }
}

function handleChatEvent(event: ChatEvent) {
  const list = state.messagesByConv[event.conversation_id]
  const generating = state.generating
  if (event.kind === 'delta') {
    // 只接受当前请求的事件，停止后到达的迟到事件一律忽略
    if (!generating || generating.requestId !== event.request_id) return
    const message = list?.find((m) => m.id === event.message_id)
    const version = message?.versions.find((v) => v.id === event.version_id)
    if (!version) return
    if (event.content_delta) version.content += event.content_delta
    if (event.reasoning_delta) version.reasoning = (version.reasoning ?? '') + event.reasoning_delta
    return
  }
  if (generating && generating.requestId === event.request_id) state.generating = null
  const message = list?.find((m) => m.id === event.message_id)
  if (message) {
    const index = message.versions.findIndex((v) => v.id === event.version.id)
    if (index >= 0) message.versions.splice(index, 1, event.version)
    else message.versions.push(event.version)
    message.active_version_id = event.version.id
  }
  upsertConversation(event.conversation)
}

export async function switchVersion(messageId: string, versionId: string) {
  try {
    const message = await invoke<Message>('set_active_version', { messageId, versionId, conversationId:state.activeId })
    const list = state.messagesByConv[state.activeId ?? ''] ?? []
    const index = list.findIndex((m) => m.id === messageId)
    if (index >= 0) list.splice(index, 1, message)
  } catch (error) {
    handleError(error, '切换版本失败')
  }
}

// -------------------------------------------------------------------- providers

export async function saveProvider(input: ProviderInput): Promise<Provider | null> {
  try {
    const provider = await invoke<Provider>('upsert_provider', { input })
    upsertProvider(provider)
    if (!state.selection || state.selection.provider_id === provider.id) {
      state.selection = { provider_id: provider.id, model_id: provider.model_id }
      void persistLastModel(state.selection)
    }
    toast('success', input.id ? '服务商配置已更新' : '服务商已添加')
    return provider
  } catch (error) {
    handleError(error, '保存服务商失败')
    return null
  }
}

export async function deleteProvider(provider: Provider) {
  const choice = await askConfirm({
    title: `删除「${provider.name}」`,
    body: '保存在 Windows 凭据管理器中的 API Key 会被清除。使用过该服务商的历史对话会保留，但需要重新配置服务商后才能继续对话。',
    buttons: [
      { label: '删除服务商', value: 'delete', kind: 'danger' },
      { label: '取消', value: 'cancel', kind: 'ghost' },
    ],
  })
  if (choice !== 'delete') return
  try {
    await invoke('delete_provider', { id: provider.id })
    state.providers = state.providers.filter((p) => p.id !== provider.id)
    for (const conversation of state.conversations) {
      if (conversation.provider_id === provider.id) conversation.provider_id = null
    }
    if (state.selection?.provider_id === provider.id) {
      const next = state.providers[0]
      state.selection = next ? { provider_id: next.id, model_id: next.model_id } : null
    }
    toast('success', '服务商已删除')
  } catch (error) {
    handleError(error, '删除服务商失败')
  }
}

export async function refreshModels(id: string): Promise<string[] | null> {
  try {
    const models = await invoke<string[]>('refresh_models', { id })
    const provider = state.providers.find((p) => p.id === id)
    if (provider) provider.models = models
    toast('success', `已刷新模型列表（${models.length} 个）`)
    return models
  } catch (error) {
    handleError(error, '刷新模型列表失败')
    return null
  }
}

export async function testConnection(id: string): Promise<ConnectionCheck | null> {
  try {
    const check = await invoke<ConnectionCheck>('test_connection', { id })
    const provider = state.providers.find((p) => p.id === id)
    if (provider) {
      provider.last_check = check
      provider.last_checked_at = check.checked_at
    }
    if (check.status === 'ok') toast('success', '连接测试通过', check.message)
    else toast('error', check.message, check.hint ?? undefined)
    return check
  } catch (error) {
    handleError(error, '连接测试失败')
    return null
  }
}

export async function testInference(id: string): Promise<InferenceCheck | null> {
  try {
    const result = await invoke<InferenceCheck>('test_inference', { id })
    if (result.ok) toast('success', result.message)
    else toast('error', result.message, result.hint ?? undefined)
    return result
  } catch (error) {
    handleError(error, '推理测试失败')
    return null
  }
}

// --------------------------------------------------------------------- settings

export function openSettings(tab: SettingsTab = 'providers') {
  state.settingsTab = tab
  state.settingsOpen = true
}

export function closeSettings() {
  state.settingsOpen = false
}

export async function updateSettings(patch: Partial<AppSettings>) {
  const next: AppSettings = { ...state.settings, ...patch }
  try {
    const saved = await invoke<AppSettings>('save_settings', { settings: next })
    state.settings = saved
    applyTheme()
  } catch (error) {
    handleError(error, '保存设置失败')
  }
}

export async function updateNetwork(input: NetworkInput) {
  try {
    const network = await invoke<NetworkSettings>('save_network', { input })
    state.network = network
    toast('success', '网络设置已保存')
  } catch (error) {
    handleError(error, '保存网络设置失败')
  }
}

// ------------------------------------------------------------------------- data

export async function refreshDataInfo() {
  try {
    state.dataInfo = await invoke<DataInfo>('data_info')
  } catch {
    // 忽略
  }
}

export async function backupDatabase() {
  const stamp = new Date().toISOString().slice(0, 19).replace(/[:T]/g, '-')
  const path = await pickSavePath(`YuAI-备份-${stamp}.sqlite`, [{ name: 'SQLite 备份', extensions: ['sqlite'] }])
  if (!path) return
  try {
    const info = await invoke<BackupInfo>('backup_database', { path })
    toast('success', '备份快照已导出', `${info.path}（${(info.size_bytes / 1024).toFixed(1)} KB）`)
  } catch (error) {
    handleError(error, '导出备份失败')
  }
}

export async function restoreDatabase() {
  const path = await pickOpenPath([{ name: 'SQLite 备份', extensions: ['sqlite', 'db'] }])
  if (!path) return
  const choice = await askConfirm({
    title: '从备份恢复',
    body: '恢复会替换当前全部本地数据（会话、消息、服务商配置与单价设置）。恢复前会自动保存一份当前数据的快照，便于回退。',
    detail: '备份不包含 API Key；恢复后需要在「设置 → 服务商」重新录入密钥。',
    buttons: [
      { label: '恢复这份备份', value: 'restore', kind: 'danger' },
      { label: '取消', value: 'cancel', kind: 'ghost' },
    ],
  })
  if (choice !== 'restore') return
  try {
    const outcome = await invoke<RestoreOutcome>('restore_database', { path })
    state.scratch=null
    state.activeId = null
    state.messagesByConv = {}
    state.loaded = {}
    state.generating = null
    state.searchResults = null
    state.searchQuery = ''
    await bootstrap()
    toast('success', '已从备份恢复', `恢复前快照已保存：${outcome.pre_restore_backup}`)
  } catch (error) {
    handleError(error, '恢复备份失败')
  }
}

export async function clearAllData(removeCredentials: boolean) {
  const choice = await askConfirm({
    title: '清空全部本地数据',
    body: '所有对话、消息版本、草稿、服务商配置、单价设置与用量记录都会被删除，且无法恢复。建议先导出备份。',
    detail: removeCredentials ? '同时会删除 Windows 凭据管理器中保存的全部 API Key 与代理密码。' : '已保存的 API Key 不会从 Windows 凭据管理器中删除。',
    buttons: [
      { label: '清空全部数据', value: 'clear', kind: 'danger' },
      { label: '取消', value: 'cancel', kind: 'ghost' },
    ],
  })
  if (choice !== 'clear') return
  try {
    await invoke('clear_all_data', { removeCredentials })
    for (const key of ['chat.labels','chat.stars','chat.models']) localStorage.removeItem(key)
    window.dispatchEvent(new Event('yuai:reset-extras'))
    state.scratch=null
    state.activeId = null
    state.messagesByConv = {}
    state.loaded = {}
    state.generating = null
    await bootstrap()
    toast('success', '本地数据已清空')
  } catch (error) {
    handleError(error, '清空数据失败')
  }
}

export function openUsage() {
  state.usageOpen = true
}

export function closeUsage() {
  state.usageOpen = false
}

export function initThemeWatcher() {
  if (typeof window === 'undefined' || !window.matchMedia) return
  mediaQuery = window.matchMedia('(prefers-color-scheme: dark)')
  mediaQuery.addEventListener('change', () => {
    if (state.settings.theme === 'system') applyTheme()
  })
  const narrowQuery = window.matchMedia('(max-width: 959.98px)')
  const syncNarrow = () => {
    state.narrow = narrowQuery.matches
    if (!state.narrow) state.sidebarDrawerOpen = false
  }
  syncNarrow()
  narrowQuery.addEventListener('change', syncNarrow)
  applyTheme()
}
