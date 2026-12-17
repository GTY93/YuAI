import type { Conversation, CostBucket, MessageVersion } from './types'

const pad = (value: number) => String(value).padStart(2, '0')

export function toDate(iso: string): Date {
  const date = new Date(iso)
  return Number.isNaN(date.getTime()) ? new Date() : date
}

export function formatTime(iso: string): string {
  const date = toDate(iso)
  return `${pad(date.getHours())}:${pad(date.getMinutes())}`
}

export function formatDateTime(iso: string): string {
  const date = toDate(iso)
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`
}

export function formatDate(iso: string): string {
  const date = toDate(iso)
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`
}

export type DayGroupLabel = '今天' | '昨天' | '最近 7 天' | '更早'

export function dayGroupOf(iso: string, reference: Date = new Date()): DayGroupLabel {
  const date = toDate(iso)
  const startOfToday = new Date(reference.getFullYear(), reference.getMonth(), reference.getDate()).getTime()
  const startOfDay = new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime()
  const diffDays = Math.round((startOfToday - startOfDay) / 86_400_000)
  if (diffDays <= 0) return '今天'
  if (diffDays === 1) return '昨天'
  if (diffDays < 7) return '最近 7 天'
  return '更早'
}

const GROUP_ORDER: DayGroupLabel[] = ['今天', '昨天', '最近 7 天', '更早']

export function groupConversations(conversations: Conversation[]): Array<{ label: DayGroupLabel; items: Conversation[] }> {
  const buckets = new Map<DayGroupLabel, Conversation[]>()
  for (const conversation of conversations) {
    const label = dayGroupOf(conversation.updated_at)
    const list = buckets.get(label) ?? []
    list.push(conversation)
    buckets.set(label, list)
  }
  return GROUP_ORDER.filter((label) => (buckets.get(label)?.length ?? 0) > 0).map((label) => ({
    label,
    items: buckets.get(label)!,
  }))
}

const numberFormatter = new Intl.NumberFormat('zh-CN')

export function formatNumber(value: number | null | undefined): string {
  if (value == null || Number.isNaN(value)) return '—'
  return numberFormatter.format(value)
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return '—'
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1)} MB`
  return `${(bytes / 1024 / 1024 / 1024).toFixed(2)} GB`
}

export function currencySymbol(currency: string): string {
  switch (currency) {
    case 'CNY':
      return '¥'
    case 'USD':
      return '$'
    default:
      return `${currency} `
  }
}

export function formatMoney(amount: number, currency: string): string {
  const symbol = currencySymbol(currency)
  const abs = Math.abs(amount)
  if (!Number.isFinite(amount)) return '无法估算'
  if (abs === 0) return `${symbol}0.0000`
  if (abs < 0.0001) return `< ${symbol}0.0001`
  if (abs < 1) return `${symbol}${amount.toFixed(4)}`
  return `${symbol}${amount.toFixed(2)}`
}

export type CostState = 'ok' | 'no_usage' | 'no_price'

export interface VersionCost {
  state: CostState
  costs: CostBucket[]
}

/** 依据生成时保存的单价快照估算费用；缺用量或单价时明确返回未知，不按 0 处理。 */
export function versionCost(version: MessageVersion): VersionCost {
  const hasUsage = version.usage_reported && version.prompt_tokens != null && version.completion_tokens != null
  if (!hasUsage) return { state: 'no_usage', costs: [] }
  if (version.price_input == null || version.price_output == null) return { state: 'no_price', costs: [] }
  const amount =
    (version.prompt_tokens! / 1_000_000) * version.price_input + (version.completion_tokens! / 1_000_000) * version.price_output
  if (!Number.isFinite(amount)) return { state: 'no_price', costs: [] }
  return { state: 'ok', costs: [{ currency: version.price_currency ?? 'CNY', amount }] }
}

export function formatCosts(costs: CostBucket[]): string {
  return costs.map((bucket) => formatMoney(bucket.amount, bucket.currency)).join(' + ')
}

/** 消息下方「用量」标签文案 */
export function usageLabel(version: MessageVersion): string {
  const cost = versionCost(version)
  if (cost.state === 'no_usage') return '未提供'
  const tokens = `${formatNumber(version.total_tokens ?? (version.prompt_tokens ?? 0) + (version.completion_tokens ?? 0))} tokens`
  if (cost.state === 'no_price') return `${tokens} · 无法估算（未设置单价）`
  return `${tokens} · 预估 ${formatCosts(cost.costs)}`
}

export function statusLabel(status: MessageVersion['status']): string {
  switch (status) {
    case 'streaming':
      return '正在生成'
    case 'stopped':
      return '已停止生成'
    case 'interrupted':
      return '生成被中断'
    case 'error':
      return '生成失败'
    default:
      return '已完成'
  }
}

export function presetLabel(preset: string): string {
  switch (preset) {
    case 'deepseek':
      return 'DeepSeek'
    case 'openai':
      return 'OpenAI'
    default:
      return '自定义兼容接口'
  }
}

export function errorKindLabel(kind?: string | null): string {
  switch (kind) {
    case 'network':
      return '网络错误'
    case 'certificate':
      return '证书错误'
    case 'timeout':
      return '请求超时'
    case 'auth':
      return '密钥无效'
    case 'balance':
      return '余额不足'
    case 'rate_limit':
      return '请求限流'
    case 'model_unsupported':
      return '模型不可用'
    case 'context_too_long':
      return '上下文过长'
    case 'server':
      return '服务异常'
    case 'config':
      return '配置问题'
    case 'storage':
      return '本地存储错误'
    case 'credential':
      return '凭据存储错误'
    case 'interrupted':
      return '连接中断'
    case 'cancelled':
      return '已取消'
    default:
      return '未知错误'
  }
}
