import { describe, expect, it, vi } from 'vitest'
import {
  dayGroupOf,
  errorKindLabel,
  formatCosts,
  formatMoney,
  groupConversations,
  usageLabel,
  versionCost,
} from '@/lib/format'
import type { Conversation, MessageVersion } from '@/lib/types'

function version(partial: Partial<MessageVersion> = {}): MessageVersion {
  return {
    id: 'v1',
    message_id: 'm1',
    seq: 1,
    content: 'x',
    status: 'complete',
    usage_reported: false,
    context_trimmed: 0,
    created_at: '2026-12-18T10:00:00.000+08:00',
    ...partial,
  }
}

describe('费用估算', () => {
  it('缺少用量时明确未知，不按 0 计算', () => {
    const cost = versionCost(version({ price_input: 2, price_output: 8, price_currency: 'CNY' }))
    expect(cost.state).toBe('no_usage')
    expect(cost.costs).toEqual([])
    expect(usageLabel(version({ price_input: 2, price_output: 8 }))).toBe('未提供')
  })

  it('缺少单价时无法估算', () => {
    const v = version({ usage_reported: true, prompt_tokens: 1000, completion_tokens: 500, total_tokens: 1500 })
    expect(versionCost(v).state).toBe('no_price')
    expect(usageLabel(v)).toBe('1,500 tokens · 无法估算（未设置单价）')
  })

  it('按每百万 Token 的单价快照计算费用', () => {
    const v = version({
      usage_reported: true,
      prompt_tokens: 1_000_000,
      completion_tokens: 500_000,
      total_tokens: 1_500_000,
      price_input: 2,
      price_output: 8,
      price_currency: 'CNY',
    })
    const cost = versionCost(v)
    expect(cost.state).toBe('ok')
    expect(cost.costs[0].amount).toBeCloseTo(6, 10)
    expect(usageLabel(v)).toBe('1,500,000 tokens · 预估 ¥6.00')
  })

  it('金额格式区分极小值与常规值', () => {
    expect(formatMoney(0, 'CNY')).toBe('¥0.0000')
    expect(formatMoney(0.00001, 'CNY')).toBe('< ¥0.0001')
    expect(formatMoney(0.01234, 'USD')).toBe('$0.0123')
    expect(formatMoney(12.345, 'CNY')).toBe('¥12.35')
    expect(formatCosts([{ currency: 'CNY', amount: 1 }, { currency: 'USD', amount: 2 }])).toBe('¥1.00 + $2.00')
  })
})

describe('日期分组', () => {
  const reference = new Date(2026, 11, 18, 12, 0, 0)

  it('按今天、昨天、最近 7 天、更早分组', () => {
    expect(dayGroupOf(new Date(2026, 11, 18, 9).toISOString(), reference)).toBe('今天')
    expect(dayGroupOf(new Date(2026, 11, 17, 23).toISOString(), reference)).toBe('昨天')
    expect(dayGroupOf(new Date(2026, 11, 14, 8).toISOString(), reference)).toBe('最近 7 天')
    expect(dayGroupOf(new Date(2026, 10, 30, 8).toISOString(), reference)).toBe('更早')
  })

  it('保持固定分组顺序并跳过空分组', () => {
    const base = { pinned: false, system_prompt: '', draft: '', message_count: 0, created_at: '' }
    const list: Conversation[] = [
      { ...base, id: 'a', title: '上周', updated_at: new Date(2026, 11, 10).toISOString() },
      { ...base, id: 'b', title: '今天', updated_at: new Date(2026, 11, 18, 8).toISOString() },
      { ...base, id: 'c', title: '昨天', updated_at: new Date(2026, 11, 17, 8).toISOString() },
    ]
    vi.useFakeTimers()
    try {
      vi.setSystemTime(reference)
      const groups = groupConversations(list)
      expect(groups.map((g) => g.label)).toEqual(['今天', '昨天', '更早'])
      expect(groups[0].items[0].id).toBe('b')
    } finally {
      vi.useRealTimers()
    }
  })
})

describe('错误分类文案', () => {
  it('覆盖需求列出的错误类型', () => {
    expect(errorKindLabel('network')).toBe('网络错误')
    expect(errorKindLabel('certificate')).toBe('证书错误')
    expect(errorKindLabel('timeout')).toBe('请求超时')
    expect(errorKindLabel('auth')).toBe('密钥无效')
    expect(errorKindLabel('balance')).toBe('余额不足')
    expect(errorKindLabel('rate_limit')).toBe('请求限流')
    expect(errorKindLabel('model_unsupported')).toBe('模型不可用')
    expect(errorKindLabel('context_too_long')).toBe('上下文过长')
    expect(errorKindLabel('server')).toBe('服务异常')
    expect(errorKindLabel('unknown-xyz')).toBe('未知错误')
  })
})
