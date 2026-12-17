// 与 Rust 侧 serde 结构一一对应（snake_case）

export type Preset = 'deepseek' | 'openai' | 'custom'
export type Role = 'user' | 'assistant'
export type GenerationStatus = 'streaming' | 'complete' | 'stopped' | 'interrupted' | 'error'
export type ProxyMode = 'direct' | 'system' | 'http' | 'socks5'
export type ThemeMode = 'system' | 'light' | 'dark'

export interface ProviderCaps {
  stream: boolean
  stream_usage: boolean
  reasoning: boolean
  temperature: boolean
  max_tokens: boolean
  temperature_value: number | null
  max_tokens_value: number | null
}

export interface ConnectionCheck {
  status: 'ok' | 'auth' | 'network' | 'model_missing' | 'error'
  message: string
  hint?: string | null
  checked_at: string
  latency_ms?: number | null
  model_count: number
}

export interface Provider {
  id: string
  name: string
  preset: Preset
  base_url: string
  model_id: string
  models: string[]
  caps: ProviderCaps
  key_configured: boolean
  key_masked?: string | null
  last_checked_at?: string | null
  last_check?: ConnectionCheck | null
  created_at: string
  updated_at: string
}

export interface ProviderInput {
  id?: string | null
  name: string
  preset: Preset
  base_url: string
  model_id: string
  api_key?: string | null
  caps?: ProviderCaps | null
  allow_host_change?: boolean
}

export interface Conversation {
  id: string
  title: string
  pinned: boolean
  provider_id?: string | null
  model_id?: string | null
  system_prompt: string
  draft: string
  message_count: number
  created_at: string
  updated_at: string
}

export interface MessageVersion {
  id: string
  message_id: string
  seq: number
  content: string
  reasoning?: string | null
  status: GenerationStatus
  model_id?: string | null
  provider_id?: string | null
  provider_name?: string | null
  prompt_tokens?: number | null
  completion_tokens?: number | null
  total_tokens?: number | null
  usage_reported: boolean
  price_input?: number | null
  price_output?: number | null
  price_currency?: string | null
  error_kind?: string | null
  error_message?: string | null
  error_hint?: string | null
  context_trimmed: number
  created_at: string
}

export interface Message {
  id: string
  conversation_id: string
  role: Role
  position: number
  active_version_id?: string | null
  created_at: string
  versions: MessageVersion[]
}

export interface ModelPrice {
  provider_id: string
  model_id: string
  input_per_million: number
  output_per_million: number
  currency: 'CNY' | 'USD'
  updated_at: string
}

export interface CostBucket {
  currency: string
  amount: number
}

export interface UsageRow {
  key: string
  label: string
  requests: number
  prompt_tokens: number
  completion_tokens: number
  total_tokens: number
  missing_usage: number
  unknown_cost: number
  costs: CostBucket[]
}

export interface UsageSummary {
  period: 'month' | 'all'
  from: string
  to: string
  totals: UsageRow
  by_model: UsageRow[]
  by_conversation: UsageRow[]
  by_month: UsageRow[]
}

export interface KnownModel {
  provider_id: string
  provider_name: string
  model_id: string
  price: ModelPrice | null
}

export interface DataInfo {
  db_path: string
  size_bytes: number
  conversations: number
  messages: number
  providers: number
  schema_version: number
}

export interface BackupInfo {
  path: string
  size_bytes: number
  created_at: string
}

export interface RestoreOutcome {
  restored_from: string
  pre_restore_backup: string
  conversations: number
  messages: number
}

export interface NetworkSettings {
  mode: ProxyMode
  host: string
  port: number
  username: string
  has_password: boolean
}

export interface NetworkInput {
  mode: ProxyMode
  host: string
  port: number
  username: string
  password?: string | null
}

export interface ModelRef {
  provider_id: string
  model_id: string
}

export interface AppSettings {
  theme: ThemeMode
  context_rounds: number
  streaming: boolean
  show_reasoning: boolean
  load_remote_images: boolean
  update_endpoint: string
  last_model?: ModelRef | null
}

export interface ChatMessage {
  role: string
  content: string
}

export interface SendInput {
  images?: string[]
  thinking?: boolean
  conversation_id: string
  text?: string | null
  provider_id?: string | null
  model_id?: string | null
  regenerate_message_id?: string | null
}

export interface SendOutcome {
  request_id: string
  conversation: Conversation
  user_message?: Message | null
  assistant_message: Message
}

export type ChatEvent =
  | {
      kind: 'delta'
      request_id: string
      conversation_id: string
      message_id: string
      version_id: string
      content_delta: string
      reasoning_delta: string
    }
  | {
      kind: 'done'
      request_id: string
      conversation_id: string
      message_id: string
      version: MessageVersion
      conversation: Conversation
    }
  | {
      kind: 'failed'
      request_id: string
      conversation_id: string
      message_id: string
      version: MessageVersion
      conversation: Conversation
    }

export interface Bootstrap {
  version: string
  settings: AppSettings
  network: NetworkSettings
  providers: Provider[]
  conversations: Conversation[]
  data: DataInfo
  app_data_dir: string
  signature_status: string
}

export interface ConversationDetail {
  conversation: Conversation
  messages: Message[]
}

export interface InferenceCheck {
  ok: boolean
  message: string
  hint?: string | null
  latency_ms: number
}

export interface UpdateInfo {
  current: string
  latest: string
  has_update: boolean
  url?: string | null
  notes?: string | null
  checked_at: string
  signature_status: string
}

export interface AppErrorPayload {
  kind: string
  message: string
  hint?: string | null
  retryable?: boolean
  status?: number | null
}

export interface PriceInput {
  provider_id: string
  model_id: string
  input_per_million: number
  output_per_million: number
  currency: 'CNY' | 'USD'
}
