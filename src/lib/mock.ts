// 仅在 `vite dev` 浏览器预览（无 Tauri 容器）时使用的内存模拟后端。
// 生产构建不会打包此文件；真实桌面端全部走 Rust 命令与 SQLite。

import type {
  AppSettings,
  Bootstrap,
  ChatEvent,
  Conversation,
  CostBucket,
  DataInfo,
  Message,
  MessageVersion,
  ModelPrice,
  NetworkSettings,
  Provider,
  ProviderCaps,
  UsageRow,
  UsageSummary,
} from './types'

const now = () => new Date().toISOString()
const minutesAgo = (m: number) => new Date(Date.now() - m * 60_000).toISOString()

function capsFor(preset: Provider['preset']): ProviderCaps {
  return {
    stream: true,
    stream_usage: true,
    reasoning: preset === 'deepseek',
    temperature: preset !== 'custom',
    max_tokens: preset !== 'custom',
    temperature_value: null,
    max_tokens_value: null,
  }
}

function version(partial: Partial<MessageVersion> & { id: string; message_id: string; seq: number }): MessageVersion {
  return {
    content: '',
    reasoning: null,
    status: 'complete',
    model_id: 'deepseek-flash',
    provider_id: 'p-deepseek',
    provider_name: 'DeepSeek',
    prompt_tokens: null,
    completion_tokens: null,
    total_tokens: null,
    usage_reported: false,
    price_input: null,
    price_output: null,
    price_currency: null,
    error_kind: null,
    error_message: null,
    error_hint: null,
    context_trimmed: 0,
    created_at: now(),
    ...partial,
  }
}

function message(partial: Partial<Message> & { id: string; conversation_id: string; role: Message['role']; position: number; versions: MessageVersion[] }): Message {
  return {
    active_version_id: partial.versions[partial.versions.length - 1]?.id ?? null,
    created_at: now(),
    ...partial,
  }
}

const SQL_QUESTION = `帮我看看这段 SQL 为什么在数据量到 200 万行之后变慢了：

\`\`\`sql
SELECT o.id, o.created_at, c.name
FROM orders o
JOIN customers c ON c.id = o.customer_id
WHERE date_trunc('day', o.created_at) = '2026-12-01'
ORDER BY o.created_at DESC
LIMIT 50;
\`\`\``

const SQL_ANSWER = `## 结论

慢的根源是 **对 \`o.created_at\` 使用了函数 \`date_trunc\`**：它让普通 B-Tree 索引失效，优化器只能对 200 万行做全表扫描后再排序。

### 建议的改法

把「对列做函数」换成「对常量做运算」，让索引能直接命中：

\`\`\`sql
SELECT o.id, o.created_at, c.name
FROM orders o
JOIN customers c ON c.id = o.customer_id
WHERE o.created_at >= '2026-12-01'
  AND o.created_at <  '2026-12-02'
ORDER BY o.created_at DESC
LIMIT 50;

CREATE INDEX CONCURRENTLY idx_orders_created_at ON orders (created_at DESC);
\`\`\`

### 优化前后对比

| 指标 | 优化前 | 优化后 |
| --- | --- | --- |
| 扫描行数 | 2,000,000 | 约 6,800 |
| 是否走索引 | 否 | 是（Index Scan） |
| 预估耗时 | 1.8 s | 12 ms |

扫描行数的估算可以用选择率公式表示：$R \\approx N \\times s$，其中 $N$ 是总行数，$s$ 是单日数据占比。

> 建议先用 \`EXPLAIN (ANALYZE, BUFFERS)\` 确认执行计划，再决定是否加索引。

参考文档：[PostgreSQL – Using EXPLAIN](https://www.postgresql.org/docs/current/using-explain.html)

![执行计划示意](https://example.com/explain-plan.png)`

const LONG_CODE_ANSWER = `## 带超时与分片处理的流式请求

下面这段 TypeScript 里有一行明显超过 120 个字符，用来检查**代码块在 820px 内容宽度内横向滚动**，而不是换行或撑破布局：

\`\`\`ts
export async function streamWithRetry(options: StreamOptions): Promise<StreamResult> {
  const controller = new AbortController()
  const timer = window.setTimeout(() => controller.abort(new DOMException('timeout', 'TimeoutError')), options.timeoutMs ?? 90_000)
  try {
    const response = await fetch(options.endpoint, { method: 'POST', headers: { 'Content-Type': 'application/json', Authorization: \`Bearer \${options.apiKey}\` }, body: JSON.stringify({ model: options.model, messages: options.messages, stream: true, stream_options: { include_usage: true } }), signal: controller.signal })
    if (!response.ok || !response.body) throw new Error(\`请求失败：HTTP \${response.status} \${await response.text()}\`)
    const reader = response.body.getReader()
    const decoder = new TextDecoder('utf-8')
    let buffer = ''
    let content = ''
    for (;;) {
      const { value, done } = await reader.read()
      if (done) break
      buffer += decoder.decode(value, { stream: true })
      const events = buffer.split(/\\r?\\n\\r?\\n/)
      buffer = events.pop() ?? ''
      for (const raw of events) {
        for (const line of raw.split(/\\r?\\n/)) {
          if (!line.startsWith('data:')) continue
          const payload = line.slice(5).trim()
          if (payload === '[DONE]') return { content, finishReason: 'stop' }
          const chunk = JSON.parse(payload)
          content += chunk.choices?.[0]?.delta?.content ?? ''
        }
      }
    }
    return { content, finishReason: 'eof' }
  } finally {
    window.clearTimeout(timer)
  }
}
\`\`\`

### 需要注意的三点

| 位置 | 现状 | 建议 |
| --- | --- | --- |
| 超时 | 只在建立连接前启动一次计时器 | 改为「空闲超时」，每收到一个分片就重置 |
| 解码 | 使用 \`{ stream: true }\` 处理跨分片的 UTF-8 | 保持；并在流结束时再调用一次 \`decoder.decode()\` 冲刷残留字节 |
| 取消 | 只依赖 \`AbortController\` | 用户点击停止时同时取消读取循环，并把已生成内容标记为「已停止」 |

> 长行在窄窗口里应保持横向滚动，不换行、不撑破布局。`

function seed(): {
  providers: Provider[]
  conversations: Conversation[]
  messages: Record<string, Message[]>
  prices: ModelPrice[]
  settings: AppSettings
  network: NetworkSettings
} {
  const providers: Provider[] = [
    {
      id: 'p-deepseek',
      name: 'DeepSeek',
      preset: 'deepseek',
      base_url: 'https://api.deepseek.com',
      model_id: 'deepseek-flash',
      models: ['deepseek-flash', 'deepseek-v4-pro'],
      caps: capsFor('deepseek'),
      key_configured: true,
      key_masked: 'sk-••••••3f9a',
      last_checked_at: minutesAgo(18),
      last_check: {
        status: 'ok',
        message: '连接正常：密钥有效，模型可用。',
        hint: '共获取到 2 个模型。',
        checked_at: minutesAgo(18),
        latency_ms: 386,
        model_count: 2,
      },
      created_at: minutesAgo(60 * 24 * 6),
      updated_at: minutesAgo(18),
    },
    {
      id: 'p-gateway',
      name: '公司网关',
      preset: 'custom',
      base_url: 'https://llm.yujian.example.com/openai/v1',
      model_id: 'qwen3-32b',
      models: ['qwen3-32b', 'glm-4.5', 'deepseek-v3'],
      caps: capsFor('custom'),
      key_configured: true,
      key_masked: 'yj-••••••7c21',
      last_checked_at: null,
      last_check: null,
      created_at: minutesAgo(60 * 24 * 3),
      updated_at: minutesAgo(60 * 24 * 3),
    },
  ]

  const conversations: Conversation[] = [
    { id: 'c-1', title: '检查 YuNote 运行状态', pinned: true, provider_id: 'p-deepseek', model_id: 'deepseek-flash', system_prompt: '', draft: '', message_count: 2, created_at: minutesAgo(120), updated_at: minutesAgo(12) },
    { id: 'c-2', title: '宇见博客选题', pinned: true, provider_id: 'p-deepseek', model_id: 'deepseek-v4-pro', system_prompt: '', draft: '', message_count: 2, created_at: minutesAgo(400), updated_at: minutesAgo(180) },
    { id: 'c-3', title: '润色英文邮件', pinned: false, provider_id: 'p-gateway', model_id: 'qwen3-32b', system_prompt: '你是严谨的商务英语编辑，保持原意、语气专业。', draft: '', message_count: 2, created_at: minutesAgo(60 * 26), updated_at: minutesAgo(60 * 25) },
    { id: 'c-4', title: '整理订阅到期时间', pinned: false, provider_id: 'p-deepseek', model_id: 'deepseek-flash', system_prompt: '', draft: '', message_count: 2, created_at: minutesAgo(60 * 50), updated_at: minutesAgo(60 * 49) },
    { id: 'c-5', title: '周报提纲', pinned: false, provider_id: 'p-deepseek', model_id: 'deepseek-flash', system_prompt: '', draft: '', message_count: 2, created_at: minutesAgo(60 * 24 * 5), updated_at: minutesAgo(60 * 24 * 5) },
    { id: 'c-6', title: 'PostgreSQL 索引选择', pinned: false, provider_id: 'p-gateway', model_id: 'qwen3-32b', system_prompt: '', draft: '', message_count: 2, created_at: minutesAgo(60 * 24 * 12), updated_at: minutesAgo(60 * 24 * 12) },
    { id: 'c-7', title: '流式请求的重试与超时', pinned: false, provider_id: 'p-deepseek', model_id: 'deepseek-flash', system_prompt: '', draft: '', message_count: 2, created_at: minutesAgo(60 * 30), updated_at: minutesAgo(60 * 29) },
  ]

  const messages: Record<string, Message[]> = {
    'c-1': [
      message({
        id: 'm-1u',
        conversation_id: 'c-1',
        role: 'user',
        position: 0,
        created_at: minutesAgo(14),
        versions: [version({ id: 'v-1u', message_id: 'm-1u', seq: 1, content: SQL_QUESTION, model_id: null, provider_id: null, provider_name: null, created_at: minutesAgo(14) })],
      }),
      message({
        id: 'm-1a',
        conversation_id: 'c-1',
        role: 'assistant',
        position: 1,
        created_at: minutesAgo(13),
        versions: [
          version({
            id: 'v-1a',
            message_id: 'm-1a',
            seq: 1,
            content: SQL_ANSWER,
            prompt_tokens: 168,
            completion_tokens: 486,
            total_tokens: 654,
            usage_reported: true,
            price_input: 2,
            price_output: 8,
            price_currency: 'CNY',
            created_at: minutesAgo(13),
          }),
        ],
      }),
    ],
    'c-2': [
      message({
        id: 'm-2u',
        conversation_id: 'c-2',
        role: 'user',
        position: 0,
        created_at: minutesAgo(200),
        versions: [version({ id: 'v-2u', message_id: 'm-2u', seq: 1, content: '给「宇见智能」的博客列 6 个 12 月的选题，偏工程实践，不要泛泛的 AI 趋势。', model_id: null, provider_id: null, provider_name: null, created_at: minutesAgo(200) })],
      }),
      message({
        id: 'm-2a',
        conversation_id: 'c-2',
        role: 'assistant',
        position: 1,
        created_at: minutesAgo(190),
        active_version_id: 'v-2a-2',
        versions: [
          version({
            id: 'v-2a-1',
            message_id: 'm-2a',
            seq: 1,
            content: '1. 把桌面客户端的密钥交给系统凭据管理器\n2. 流式响应的取消与断线恢复\n3. 本地 SQLite 的备份与恢复\n4. 中文输入法下的回车键陷阱\n5. 小团队怎么做 UI 走查\n6. 从零搭建可复现的 Windows 构建流水线',
            reasoning: '先列宽泛方向，再收敛到工程实践。',
            model_id: 'deepseek-v4-pro',
            prompt_tokens: 96,
            completion_tokens: 120,
            total_tokens: 216,
            usage_reported: true,
            price_input: 4,
            price_output: 16,
            price_currency: 'CNY',
            created_at: minutesAgo(195),
          }),
          version({
            id: 'v-2a-2',
            message_id: 'm-2a',
            seq: 2,
            content: `## 12 月选题（偏工程实践）

| 序号 | 选题 | 核心看点 |
| --- | --- | --- |
| 1 | 把桌面客户端的密钥交给系统凭据管理器 | Windows Credential Manager 的读写、失败时不降级为明文 |
| 2 | 流式响应的取消与断线恢复 | 请求 ID 绑定、迟到事件丢弃、已生成内容落盘 |
| 3 | 本地 SQLite 的备份与恢复 | \`VACUUM INTO\` 一致性快照、恢复前校验与自动回滚副本 |
| 4 | 中文输入法下的回车键陷阱 | composition 事件、候选确认不误发送 |
| 5 | 桌面端 Markdown 渲染的安全边界 | 禁用原始 HTML、外链确认、远程图片默认不加载 |
| 6 | 从零搭建可复现的 Windows 构建流水线 | 锁定依赖、CI 无真实密钥也能跑通 |

### 写作顺序建议

1. 先写第 1、2 篇，它们共享同一套「本地优先」的叙事；
2. 第 3、5 篇适合放在月末，作为安全与数据主题的收尾；
3. 每篇控制在 2,500 字以内，配一张真实截图。

> 估算阅读时长：$t \\approx \\frac{L}{400}$ 分钟（$L$ 为正文字数）。`,
            reasoning: '用户要的是工程实践而不是趋势综述，所以先按「可复现、可验证」的标准筛掉泛泛的题目，再补齐每篇的核心看点和写作顺序。',
            model_id: 'deepseek-v4-pro',
            prompt_tokens: 420,
            completion_tokens: 380,
            total_tokens: 800,
            usage_reported: true,
            price_input: 4,
            price_output: 16,
            price_currency: 'CNY',
            created_at: minutesAgo(190),
          }),
        ],
      }),
    ],
    'c-3': [
      message({
        id: 'm-3u',
        conversation_id: 'c-3',
        role: 'user',
        position: 0,
        created_at: minutesAgo(60 * 25),
        versions: [version({ id: 'v-3u', message_id: 'm-3u', seq: 1, content: '帮我把下面这段话改得更正式、更适合发给客户：\n\n"我们下周会把新版本发给你们，到时候有问题随时说。"', model_id: null, provider_id: null, provider_name: null, created_at: minutesAgo(60 * 25) })],
      }),
      message({
        id: 'm-3a',
        conversation_id: 'c-3',
        role: 'assistant',
        position: 1,
        created_at: minutesAgo(60 * 25),
        versions: [
          version({
            id: 'v-3a',
            message_id: 'm-3a',
            seq: 1,
            content: 'Dear Team,\n\nWe plan to release the new version to you next week. Should you have any questions after receiving it, please feel free to reach out at any time.\n\nBest regards,',
            status: 'stopped',
            model_id: 'qwen3-32b',
            provider_id: 'p-gateway',
            provider_name: '公司网关',
            created_at: minutesAgo(60 * 25),
          }),
        ],
      }),
    ],
    'c-4': [
      message({
        id: 'm-4u',
        conversation_id: 'c-4',
        role: 'user',
        position: 0,
        created_at: minutesAgo(60 * 49),
        versions: [version({ id: 'v-4u', message_id: 'm-4u', seq: 1, content: '我订阅了 Figma、Notion、GitHub Copilot、1Password 和域名，帮我整理成一张到期时间表，并提醒哪些可以按月付。', model_id: null, provider_id: null, provider_name: null, created_at: minutesAgo(60 * 49) })],
      }),
      message({
        id: 'm-4a',
        conversation_id: 'c-4',
        role: 'assistant',
        position: 1,
        created_at: minutesAgo(60 * 49),
        versions: [
          version({
            id: 'v-4a',
            message_id: 'm-4a',
            seq: 1,
            content: '我还不知道你每项服务的具体到期日。把账单邮件里的日期发我，我可以按下面这张表帮你排好：\n\n| 服务 | 计费周期 | 到期日 | 是否可月付 |\n| --- | --- | --- | --- |\n| Figma | 年付 | 待补充 | 是 |\n| Notion | 月付 | 待补充 | 是 |\n| GitHub Copilot | 月付 | 待补充 | 是 |\n| 1Password | 年付 | 待补充 | 是 |\n| 域名 | 年付 | 待补充 | 否 |',
            prompt_tokens: 152,
            completion_tokens: 208,
            total_tokens: 360,
            usage_reported: true,
            price_input: 2,
            price_output: 8,
            price_currency: 'CNY',
            created_at: minutesAgo(60 * 49),
          }),
        ],
      }),
    ],
    'c-5': [
      message({
        id: 'm-5u',
        conversation_id: 'c-5',
        role: 'user',
        position: 0,
        created_at: minutesAgo(60 * 24 * 5),
        versions: [version({ id: 'v-5u', message_id: 'm-5u', seq: 1, content: '帮我写一份本周周报提纲。', model_id: null, provider_id: null, provider_name: null, created_at: minutesAgo(60 * 24 * 5) })],
      }),
      message({
        id: 'm-5a',
        conversation_id: 'c-5',
        role: 'assistant',
        position: 1,
        created_at: minutesAgo(60 * 24 * 5),
        versions: [
          version({
            id: 'v-5a',
            message_id: 'm-5a',
            seq: 1,
            content: '',
            status: 'error',
            error_kind: 'rate_limit',
            error_message: '请求过于频繁或已达到速率限制（HTTP 429）。',
            error_hint: '稍等片刻后重试；如持续出现，请检查服务商套餐配额。',
            created_at: minutesAgo(60 * 24 * 5),
          }),
        ],
      }),
    ],
    'c-6': [
      message({
        id: 'm-6u',
        conversation_id: 'c-6',
        role: 'user',
        position: 0,
        created_at: minutesAgo(60 * 24 * 12),
        versions: [version({ id: 'v-6u', message_id: 'm-6u', seq: 1, content: 'orders 表有 (customer_id, created_at) 两个查询条件，应该建两个单列索引还是联合索引？', model_id: null, provider_id: null, provider_name: null, created_at: minutesAgo(60 * 24 * 12) })],
      }),
      message({
        id: 'm-6a',
        conversation_id: 'c-6',
        role: 'assistant',
        position: 1,
        created_at: minutesAgo(60 * 24 * 12),
        versions: [
          version({
            id: 'v-6a',
            message_id: 'm-6a',
            seq: 1,
            content: '优先考虑联合索引 `(customer_id, created_at)`：等值列在前、范围列在后，可以同时满足过滤与排序。\n\n如果还有只按 `created_at` 的查询，再补一个单列索引。',
            status: 'interrupted',
            model_id: 'qwen3-32b',
            provider_id: 'p-gateway',
            provider_name: '公司网关',
            error_kind: 'interrupted',
            error_message: '连接在生成完成前中断，已保留已生成的内容。',
            error_hint: '可手动点击「重试」重新生成；YuAI 不会自动重复请求。',
            created_at: minutesAgo(60 * 24 * 12),
          }),
        ],
      }),
    ],
    'c-7': [
      message({
        id: 'm-7u',
        conversation_id: 'c-7',
        role: 'user',
        position: 0,
        created_at: minutesAgo(60 * 29),
        versions: [version({ id: 'v-7u', message_id: 'm-7u', seq: 1, content: '这段流式请求代码里，超时和分片处理有没有问题？', model_id: null, provider_id: null, provider_name: null, created_at: minutesAgo(60 * 29) })],
      }),
      message({
        id: 'm-7a',
        conversation_id: 'c-7',
        role: 'assistant',
        position: 1,
        created_at: minutesAgo(60 * 29),
        versions: [
          version({
            id: 'v-7a',
            message_id: 'm-7a',
            seq: 1,
            content: LONG_CODE_ANSWER,
            model_id: 'deepseek-flash',
            provider_id: 'p-deepseek',
            provider_name: 'DeepSeek',
            prompt_tokens: 210,
            completion_tokens: 640,
            total_tokens: 850,
            usage_reported: true,
            price_input: 2,
            price_output: 8,
            price_currency: 'CNY',
            created_at: minutesAgo(60 * 29),
          }),
        ],
      }),
    ],
  }

  const prices: ModelPrice[] = [
    { provider_id: 'p-deepseek', model_id: 'deepseek-flash', input_per_million: 2, output_per_million: 8, currency: 'CNY', updated_at: minutesAgo(60 * 24 * 2) },
    { provider_id: 'p-deepseek', model_id: 'deepseek-v4-pro', input_per_million: 4, output_per_million: 16, currency: 'CNY', updated_at: minutesAgo(60 * 24 * 2) },
  ]

  const settings: AppSettings = {
    theme: 'dark',
    context_rounds: 0,
    streaming: true,
    show_reasoning: true,
    load_remote_images: false,
    update_endpoint: 'https://api.github.com/repos/GTY93/YuAI/releases',
    last_model: { provider_id: 'p-deepseek', model_id: 'deepseek-flash' },
  }

  const network: NetworkSettings = { mode: 'direct', host: '', port: 7890, username: '', has_password: false }

  return { providers, conversations, messages, prices, settings, network }
}

const db = seed()
let seq = 100
const nextId = (prefix: string) => `${prefix}-${++seq}`

type Listener = (event: ChatEvent) => void
const listeners = new Set<Listener>()
const timers = new Map<string, { timer: number; cancelled: boolean }>()

export function mockListen(handler: Listener): () => void {
  listeners.add(handler)
  return () => listeners.delete(handler)
}

function emit(event: ChatEvent) {
  for (const listener of [...listeners]) listener(event)
}

function fail(kind: string, message: string, hint?: string): never {
  const error = new Error(message) as Error & { kind: string; hint?: string }
  error.kind = kind
  error.hint = hint
  throw error
}

function conversationOf(id: string): Conversation {
  const conversation = db.conversations.find((item) => item.id === id)
  if (!conversation) fail('config', '找不到该对话。', '请新建一个对话继续。')
  return conversation
}

function refreshCounts(conversation: Conversation) {
  conversation.message_count = db.messages[conversation.id]?.length ?? 0
  conversation.updated_at = now()
}

function dataInfo(): DataInfo {
  return {
    db_path: 'C:\\Users\\yu\\AppData\\Roaming\\ai.yujian.yuai\\yuai.sqlite3',
    size_bytes: 188416,
    conversations: db.conversations.length,
    messages: Object.values(db.messages).reduce((sum, list) => sum + list.length, 0),
    providers: db.providers.length,
    schema_version: 1,
  }
}

const REPLIES = [
  `好的，我按这个方向整理一下。

## 思路

1. **先对齐目标**：把「想解决什么问题」写成一句话，避免中途跑偏。
2. **再拆步骤**：每一步都要能独立验证，失败时可以只回退这一步。
3. **最后留痕**：把关键决定和结果记下来，方便下次继续。

\`\`\`ts
// 把一次请求封装成可取消的任务
const controller = new AbortController()
const timer = setTimeout(() => controller.abort(), 30_000)
try {
  const response = await fetch(url, { signal: controller.signal })
  return await response.json()
} finally {
  clearTimeout(timer)
}
\`\`\`

| 阶段 | 产出 | 验收方式 |
| --- | --- | --- |
| 对齐 | 一句话目标 | 双方复述一致 |
| 拆解 | 3–5 个步骤 | 每步可单独验证 |
| 收尾 | 记录与复盘 | 下次能直接复用 |

> 这是开发预览模式下的模拟回复；在桌面客户端里，内容来自你配置的服务商。`,
  `可以，下面给你一个可以直接照着做的版本。

### 第一步：明确边界

先写下「必须做到」和「明确不做」各三条，边界清楚之后，后面的取舍会快很多。

### 第二步：最小可验证版本

- 只保留一条主路径，先把这条路径跑通；
- 每个环节都留下可观察的输出；
- 任何失败都要有明确提示，而不是静默重试。

\`\`\`sql
SELECT id, title, updated_at
FROM notes
WHERE instr(lower(title), lower('周报')) > 0
ORDER BY updated_at DESC
LIMIT 20;
\`\`\`

### 第三步：记录

把这次的做法写成三行：**做了什么、为什么这样做、下次怎么改**。这三行比一份长文档更有用。

> 这是开发预览模式下的模拟回复；在桌面客户端里，内容来自你配置的服务商。`,
]

function usageFor(conversation: Conversation, content: string) {
  const price = db.prices.find((p) => p.provider_id === conversation.provider_id && p.model_id === conversation.model_id)
  const prompt = 96 + (content.length % 37)
  const completion = Math.max(24, Math.round(content.length / 2.2))
  return {
    prompt_tokens: prompt,
    completion_tokens: completion,
    total_tokens: prompt + completion,
    usage_reported: true,
    price_input: price?.input_per_million ?? null,
    price_output: price?.output_per_million ?? null,
    price_currency: price?.currency ?? null,
  }
}

function streamReply(requestId: string, conversation: Conversation, target: Message, versionId: string, reply: string) {
  const versionRef = target.versions.find((v) => v.id === versionId)!
  let cursor = 0
  const entry = { timer: 0, cancelled: false }
  timers.set(requestId, entry)

  const tick = () => {
    if (entry.cancelled) return
    const step = 10 + Math.floor(Math.random() * 10)
    const chunk = reply.slice(cursor, cursor + step)
    cursor += step
    versionRef.content += chunk
    emit({
      kind: 'delta',
      request_id: requestId,
      conversation_id: conversation.id,
      message_id: target.id,
      version_id: versionId,
      content_delta: chunk,
      reasoning_delta: '',
    })
    if (cursor < reply.length) {
      entry.timer = window.setTimeout(tick, 38)
      return
    }
    const stopped = false
    finish(stopped)
  }

  const finish = (stopped: boolean) => {
    timers.delete(requestId)
    versionRef.status = stopped ? 'stopped' : 'complete'
    if (!stopped) Object.assign(versionRef, usageFor(conversation, reply))
    refreshCounts(conversation)
    emit({
      kind: stopped ? 'done' : 'done',
      request_id: requestId,
      conversation_id: conversation.id,
      message_id: target.id,
      version: { ...versionRef },
      conversation: { ...conversation },
    })
  }

  entry.timer = window.setTimeout(tick, 120)
  ;(entry as unknown as { finish: (stopped: boolean) => void }).finish = finish
}

function rowsFor(records: Array<{ key: string; label: string; version: MessageVersion }>): UsageRow[] {
  const map = new Map<string, UsageRow & { costMap: Map<string, number> }>()
  for (const record of records) {
    const row = map.get(record.key) ?? {
      key: record.key,
      label: record.label,
      requests: 0,
      prompt_tokens: 0,
      completion_tokens: 0,
      total_tokens: 0,
      missing_usage: 0,
      unknown_cost: 0,
      costs: [],
      costMap: new Map<string, number>(),
    }
    row.requests += 1
    const v = record.version
    if (v.usage_reported && v.prompt_tokens != null && v.completion_tokens != null) {
      row.prompt_tokens += v.prompt_tokens
      row.completion_tokens += v.completion_tokens
      row.total_tokens += v.total_tokens ?? v.prompt_tokens + v.completion_tokens
      if (v.price_input != null && v.price_output != null) {
        const currency = v.price_currency ?? 'CNY'
        const cost = (v.prompt_tokens / 1_000_000) * v.price_input + (v.completion_tokens / 1_000_000) * v.price_output
        row.costMap.set(currency, (row.costMap.get(currency) ?? 0) + cost)
      } else {
        row.unknown_cost += 1
      }
    } else {
      row.missing_usage += 1
      row.unknown_cost += 1
    }
    map.set(record.key, row)
  }
  return [...map.values()].map(({ costMap, ...row }) => ({
    ...row,
    costs: [...costMap.entries()].map(([currency, amount]) => ({ currency, amount })),
  }))
}

function usageSummary(period: string): UsageSummary {
  const monthPrefix = now().slice(0, 7)
  const records: Array<{ conv: Conversation; version: MessageVersion }> = []
  for (const conversation of db.conversations) {
    for (const msg of db.messages[conversation.id] ?? []) {
      if (msg.role !== 'assistant') continue
      const active = msg.versions.find((v) => v.id === msg.active_version_id) ?? msg.versions[msg.versions.length - 1]
      if (active && ['complete', 'stopped', 'interrupted', 'error'].includes(active.status)) {
        records.push({ conv: conversation, version: active })
      }
    }
  }
  const scoped = records.filter((r) => period !== 'month' || r.version.created_at.slice(0, 7) === monthPrefix)
  const totals = rowsFor(scoped.map((r) => ({ key: 'total', label: '全部', version: r.version })))[0] ?? {
    key: 'total',
    label: '全部',
    requests: 0,
    prompt_tokens: 0,
    completion_tokens: 0,
    total_tokens: 0,
    missing_usage: 0,
    unknown_cost: 0,
    costs: [],
  }
  const byModel = rowsFor(scoped.map((r) => ({ key: `${r.version.provider_id}|${r.version.model_id}`, label: `${r.version.provider_name} · ${r.version.model_id}`, version: r.version })))
  const byConversation = rowsFor(scoped.map((r) => ({ key: r.conv.id, label: r.conv.title, version: r.version })))
  const byMonth = rowsFor(records.map((r) => ({ key: r.version.created_at.slice(0, 7), label: r.version.created_at.slice(0, 7), version: r.version })))
  return {
    period: period === 'month' ? 'month' : 'all',
    from: period === 'month' ? `${monthPrefix}-01` : '2026-01-01',
    to: now().slice(0, 10),
    totals,
    by_model: byModel,
    by_conversation: byConversation,
    by_month: byMonth.sort((a, b) => b.key.localeCompare(a.key)),
  }
}

function stripNulls<T extends object>(value: T): T {
  return value
}

export async function mockInvoke(command: string, args: Record<string, unknown>): Promise<unknown> {
  await new Promise((resolve) => setTimeout(resolve, 40))
  switch (command) {
    case 'bootstrap': {
      const bootstrap: Bootstrap = {
        version: '1.0.0-alpha.4',
        settings: db.settings,
        network: db.network,
        providers: db.providers,
        conversations: [...db.conversations].sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.updated_at.localeCompare(a.updated_at)),
        data: dataInfo(),
        app_data_dir: 'C:\\Users\\yu\\AppData\\Roaming\\ai.yujian.yuai',
        signature_status: '未签名（开发构建，安装包未进行代码签名）',
      }
      return bootstrap
    }
    case 'scratch_chat': {
      const prior=db.conversations.find(c=>c.id.startsWith('temp:'))
      if(prior){
        delete db.messages[prior.id]
        db.conversations.splice(db.conversations.indexOf(prior),1)
      }
      if(!args.start)return null
      const c=await mockInvoke('create_conversation',{}) as Conversation
      const row=conversationOf(c.id)
      delete db.messages[c.id]
      row.id='temp:'+c.id
      row.title='临时对话'
      db.messages[row.id]=[]
      return {...row}
    }
    case 'fork_chat':
    case 'remove_turn': {
      const c=conversationOf(String(args.id))
      const items=db.messages[c.id]
      const idx=items.findIndex(m=>m.id===args.mid)
      if(idx<0)throw Error('消息不存在')
      if(command==='remove_turn'){
        items.splice(idx,items[idx].role==='user'&&items[idx+1]?.role==='assistant'?2:1)
        refreshCounts(c)
        return structuredClone(items)
      }
      const target=items[idx]
      const draft=args.edit?target.versions.find(v=>v.id===target.active_version_id)?.content??'':''
      const fork={...c,id:nextId('c'),draft,title:'分支 · '+c.title,pinned:false}
      db.messages[fork.id]=structuredClone(items.slice(0,idx+(args.edit?0:1))).map(m=>({...m,id:nextId('m'),conversation_id:fork.id}))
      refreshCounts(fork)
      db.conversations.unshift(fork)
      return {...fork}
    }
    case 'create_conversation': {
      const conversation: Conversation = {
        id: nextId('c'),
        title: '新对话',
        pinned: false,
        provider_id: (args.providerId as string) ?? null,
        model_id: (args.modelId as string) ?? null,
        system_prompt: '',
        draft: '',
        message_count: 0,
        created_at: now(),
        updated_at: now(),
      }
      db.conversations.unshift(conversation)
      db.messages[conversation.id] = []
      return { ...conversation }
    }
    case 'get_conversation': {
      const id = args.id as string
      const conversation = conversationOf(id)
      return { conversation: { ...conversation }, messages: structuredClone(db.messages[id] ?? []) }
    }
    case 'rename_conversation': {
      const conversation = conversationOf(args.id as string)
      conversation.title = (args.title as string).trim().slice(0, 80) || conversation.title
      refreshCounts(conversation)
      return { ...conversation }
    }
    case 'pin_conversation': {
      const conversation = conversationOf(args.id as string)
      conversation.pinned = Boolean(args.pinned)
      return { ...conversation }
    }
    case 'set_system_prompt': {
      const conversation = conversationOf(args.id as string)
      conversation.system_prompt = args.prompt as string
      return { ...conversation }
    }
    case 'set_conversation_provider': {
      const conversation = conversationOf(args.id as string)
      conversation.provider_id = (args.providerId as string) ?? null
      conversation.model_id = (args.modelId as string) ?? null
      return { ...conversation }
    }
    case 'delete_conversation': {
      db.conversations = db.conversations.filter((c) => c.id !== args.id)
      delete db.messages[args.id as string]
      return null
    }
    case 'save_draft': {
      const conversation = db.conversations.find((c) => c.id === args.id)
      if (conversation) conversation.draft = args.draft as string
      return null
    }
    case 'search_conversations': {
      const needle = String(args.query ?? '').trim().toLowerCase()
      if (!needle) return db.conversations.map((c) => ({ ...c }))
      return db.conversations
        .filter((c) => {
          if (c.title.toLowerCase().includes(needle)) return true
          return (db.messages[c.id] ?? []).some((m) => (m.versions.find((v) => v.id === m.active_version_id)?.content ?? '').toLowerCase().includes(needle))
        })
        .map((c) => ({ ...c }))
    }
    case 'export_conversation': {
      return args.path as string
    }
    case 'upsert_provider': {
      const input = args.input as { id?: string; name: string; preset: Provider['preset']; base_url: string; model_id: string; api_key?: string }
      const existing = input.id ? db.providers.find((p) => p.id === input.id) : undefined
      if (existing) {
        existing.name = input.name || existing.name
        existing.preset = input.preset
        existing.base_url = input.base_url
        existing.model_id = input.model_id
        existing.updated_at = now()
        if (input.api_key) existing.key_masked = `${input.api_key.slice(0, 3)}••••••${input.api_key.slice(-4)}`
        return { ...existing }
      }
      const provider: Provider = {
        id: nextId('p'),
        name: input.name || '自定义服务商',
        preset: input.preset,
        base_url: input.base_url,
        model_id: input.model_id,
        models: [input.model_id],
        caps: capsFor(input.preset),
        key_configured: true,
        key_masked: input.api_key ? `${input.api_key.slice(0, 3)}••••••${input.api_key.slice(-4)}` : '••••••',
        last_checked_at: null,
        last_check: null,
        created_at: now(),
        updated_at: now(),
      }
      db.providers.push(provider)
      return { ...provider }
    }
    case 'delete_provider': {
      db.providers = db.providers.filter((p) => p.id !== args.id)
      for (const c of db.conversations) {
        if (c.provider_id === args.id) c.provider_id = null
      }
      return null
    }
    case 'refresh_models': {
      const provider = db.providers.find((p) => p.id === args.id)
      if (!provider) fail('config', '找不到该服务商。')
      provider.models = provider.preset === 'deepseek' ? ['deepseek-flash', 'deepseek-v4-pro'] : [provider.model_id, 'qwen3-32b', 'glm-4.5']
      return provider.models
    }
    case 'test_connection': {
      const provider = db.providers.find((p) => p.id === args.id)
      if (!provider) fail('config', '找不到该服务商。')
      const check = {
        status: 'ok' as const,
        message: '连接正常：密钥有效，模型可用。',
        hint: `共获取到 ${provider.models.length} 个模型。`,
        checked_at: now(),
        latency_ms: 312,
        model_count: provider.models.length,
      }
      provider.last_check = check
      provider.last_checked_at = check.checked_at
      return check
    }
    case 'test_inference': {
      return { ok: true, message: '推理正常，模型回复：正常', hint: null, latency_ms: 642 }
    }
    case 'send_message': {
      const input = args.input as { conversation_id: string; text?: string; provider_id?: string; model_id?: string; regenerate_message_id?: string }
      const conversation = conversationOf(input.conversation_id)
      const provider = db.providers.find((p) => p.id === (input.provider_id ?? conversation.provider_id)) ?? db.providers[0]
      if (!provider) fail('config', '还没有选择模型。', '请先到「设置 → 服务商」添加服务商。')
      const modelId = input.model_id ?? conversation.model_id ?? provider.model_id
      const requestId = nextId('req')
      let userMessage: Message | null = null
      let assistantMessage: Message
      if (input.regenerate_message_id) {
        assistantMessage = db.messages[conversation.id].find((m) => m.id === input.regenerate_message_id)!
        const newVersion = version({
          id: nextId('v'),
          message_id: assistantMessage.id,
          seq: assistantMessage.versions.length + 1,
          content: '',
          status: 'streaming',
          model_id: modelId,
          provider_id: provider.id,
          provider_name: provider.name,
        })
        assistantMessage.versions.push(newVersion)
        assistantMessage.active_version_id = newVersion.id
      } else {
        const text = (input.text ?? '').trim()
        userMessage = message({
          id: nextId('m'),
          conversation_id: conversation.id,
          role: 'user',
          position: (db.messages[conversation.id]?.length ?? 0),
          created_at: now(),
          versions: [version({ id: nextId('v'), message_id: '', seq: 1, content: text, model_id: null, provider_id: null, provider_name: null })],
        })
        userMessage.versions[0].message_id = userMessage.id
        const assistantVersion = version({
          id: nextId('v'),
          message_id: '',
          seq: 1,
          content: '',
          status: 'streaming',
          model_id: modelId,
          provider_id: provider.id,
          provider_name: provider.name,
        })
        assistantMessage = message({
          id: nextId('m'),
          conversation_id: conversation.id,
          role: 'assistant',
          position: userMessage.position + 1,
          created_at: now(),
          versions: [assistantVersion],
        })
        assistantVersion.message_id = assistantMessage.id
        assistantMessage.active_version_id = assistantVersion.id
        db.messages[conversation.id] = [...(db.messages[conversation.id] ?? []), userMessage, assistantMessage]
        if (conversation.title === '新对话') conversation.title = text.replace(/\s+/g, ' ').slice(0, 28) || '新对话'
      }
      conversation.provider_id = provider.id
      conversation.model_id = modelId
      refreshCounts(conversation)
      const reply = REPLIES[Math.abs(conversation.id.length + conversation.title.length) % REPLIES.length]
      streamReply(requestId, conversation, assistantMessage, assistantMessage.active_version_id!, reply)
      return {
        request_id: requestId,
        conversation: { ...conversation },
        user_message: userMessage ? structuredClone(userMessage) : null,
        assistant_message: structuredClone(assistantMessage),
      }
    }
    case 'stop_generation': {
      const entry = timers.get(args.requestId as string)
      if (!entry) return false
      entry.cancelled = true
      clearTimeout(entry.timer)
      const finish = (entry as unknown as { finish: (stopped: boolean) => void }).finish
      finish?.(true)
      return true
    }
    case 'set_active_version': {
      const messageId = args.messageId as string
      for (const list of Object.values(db.messages)) {
        const target = list.find((m) => m.id === messageId)
        if (target) {
          target.active_version_id = args.versionId as string
          return structuredClone(target)
        }
      }
      fail('config', '找不到该消息。')
      break
    }
    case 'save_settings': {
      db.settings = { ...db.settings, ...(args.settings as AppSettings) }
      return db.settings
    }
    case 'save_network': {
      const input = args.input as { mode: NetworkSettings['mode']; host: string; port: number; username: string; password?: string | null }
      db.network = { mode: input.mode, host: input.host, port: input.port, username: input.username, has_password: Boolean(input.password) || db.network.has_password }
      return { ...db.network }
    }
    case 'get_usage': {
      return usageSummary((args.period as string) ?? 'all')
    }
    case 'known_models': {
      const out: Array<{ provider_id: string; provider_name: string; model_id: string; price: ModelPrice | null }> = []
      for (const provider of db.providers) {
        for (const model of [provider.model_id, ...provider.models]) {
          if (out.some((item) => item.provider_id === provider.id && item.model_id === model)) continue
          out.push({
            provider_id: provider.id,
            provider_name: provider.name,
            model_id: model,
            price: db.prices.find((p) => p.provider_id === provider.id && p.model_id === model) ?? null,
          })
        }
      }
      return out
    }
    case 'set_model_price': {
      const input = args.input as { provider_id: string; model_id: string; input_per_million: number; output_per_million: number; currency: 'CNY' | 'USD' }
      const price: ModelPrice = { ...input, updated_at: now() }
      db.prices = db.prices.filter((p) => !(p.provider_id === input.provider_id && p.model_id === input.model_id))
      db.prices.push(price)
      return price
    }
    case 'delete_model_price': {
      db.prices = db.prices.filter((p) => !(p.provider_id === args.providerId && p.model_id === args.modelId))
      return null
    }
    case 'data_info':
      return dataInfo()
    case 'backup_database':
      return { path: args.path as string, size_bytes: 188416, created_at: now() }
    case 'restore_database':
      return { restored_from: args.path as string, pre_restore_backup: 'C:\\Users\\yu\\AppData\\Roaming\\ai.yujian.yuai\\yuai-pre-restore-20261218-003000.sqlite', conversations: db.conversations.length, messages: dataInfo().messages }
    case 'clear_all_data': {
      db.conversations = []
      db.messages = {}
      db.providers = []
      db.prices = []
      return null
    }
    case 'find_release': return null
    case 'check_update':
      return {
        current: '1.0.0-alpha.4',
        latest: '1.0.0-alpha.4',
        has_update: false,
        url: null,
        notes: null,
        checked_at: now(),
        signature_status: '未签名（开发构建，安装包未进行代码签名）',
      }
    default:
      throw new Error(`未实现的模拟命令：${command}`)
  }
  return stripNulls({})
}

export type { CostBucket }
