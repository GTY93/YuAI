<script setup lang="ts">
import { CircleAlert, X } from '@lucide/vue'
import { onBeforeUnmount, onMounted, reactive, ref } from 'vue'
import { invoke } from '@/lib/bridge'
import { formatCosts, formatMoney, formatNumber } from '@/lib/format'
import type { KnownModel, UsageRow, UsageSummary } from '@/lib/types'
import { closeUsage, handleError, state, toast } from '@/stores/app'

const period = ref<'month' | 'all'>('month')
const summary = ref<UsageSummary | null>(null)
const models = ref<KnownModel[]>([])
const loading = ref(false)
const savingKey = ref<string | null>(null)

interface PriceDraft {
  input: string
  output: string
  currency: 'CNY' | 'USD'
}

const drafts = reactive<Record<string, PriceDraft>>({})

function modelKey(providerId: string, modelId: string) {
  return `${providerId}|${modelId}`
}

function fillDrafts(list: KnownModel[]) {
  for (const model of list) {
    const key = modelKey(model.provider_id, model.model_id)
    drafts[key] = {
      input: model.price ? String(model.price.input_per_million) : '',
      output: model.price ? String(model.price.output_per_million) : '',
      currency: (model.price?.currency as 'CNY' | 'USD') ?? 'CNY',
    }
  }
}

async function load() {
  loading.value = true
  try {
    const [usage, known] = await Promise.all([
      invoke<UsageSummary>('get_usage', { period: period.value }),
      invoke<KnownModel[]>('known_models'),
    ])
    summary.value = usage
    models.value = known
    fillDrafts(known)
  } catch (error) {
    handleError(error, '加载用量统计失败')
  } finally {
    loading.value = false
  }
}

async function savePrice(model: KnownModel) {
  const key = modelKey(model.provider_id, model.model_id)
  const draft = drafts[key]
  const input = Number(draft.input)
  const output = Number(draft.output)
  if (draft.input === '' || draft.output === '' || !Number.isFinite(input) || !Number.isFinite(output) || input < 0 || output < 0) {
    toast('error', '请填写有效的单价', '单价为每百万 Token 的价格，必须是不小于 0 的数字。')
    return
  }
  savingKey.value = key
  try {
    await invoke('set_model_price', {
      input: {
        provider_id: model.provider_id,
        model_id: model.model_id,
        input_per_million: input,
        output_per_million: output,
        currency: draft.currency,
      },
    })
    toast('success', '单价已保存', '仅影响之后生成的回答，已有回答保留生成时的价格快照。')
    await load()
  } catch (error) {
    handleError(error, '保存单价失败')
  } finally {
    savingKey.value = null
  }
}

async function clearPrice(model: KnownModel) {
  savingKey.value = modelKey(model.provider_id, model.model_id)
  try {
    await invoke('delete_model_price', { providerId: model.provider_id, modelId: model.model_id })
    await load()
  } catch (error) {
    handleError(error, '删除单价失败')
  } finally {
    savingKey.value = null
  }
}

function switchPeriod(value: 'month' | 'all') {
  if (period.value === value) return
  period.value = value
  void load()
}

function onKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape' && !state.dialog) {
    event.stopPropagation()
    closeUsage()
  }
}

onMounted(() => {
  document.addEventListener('keydown', onKeydown, true)
  void load()
})
onBeforeUnmount(() => document.removeEventListener('keydown', onKeydown, true))

function costText(row: UsageRow): string {
  if (!row.costs.length) return '—'
  return formatCosts(row.costs)
}
</script>

<template>
  <Teleport to="body">
    <div class="usage-overlay" @click.self="closeUsage">
      <section class="usage-panel" role="dialog" aria-modal="true" aria-label="用量统计">
        <header class="usage-head">
          <div>
            <h2>用量统计</h2>
            <p>按消息、会话与月份汇总服务商返回的实际 Token 用量与估算费用。</p>
          </div>
          <button type="button" class="icon-btn" title="关闭（Esc）" aria-label="关闭用量统计" @click="closeUsage">
            <X :size="19" />
          </button>
        </header>

        <div class="usage-body">
          <div class="usage-toolbar">
            <div class="segmented" role="tablist" aria-label="统计周期">
              <button type="button" :class="{ selected: period === 'month' }" role="tab" :aria-selected="period === 'month'" @click="switchPeriod('month')">
                本月
              </button>
              <button type="button" :class="{ selected: period === 'all' }" role="tab" :aria-selected="period === 'all'" @click="switchPeriod('all')">
                全部
              </button>
            </div>
            <span v-if="summary" class="range">{{ summary.from || '—' }} 至 {{ summary.to }}</span>
            <span v-if="loading" class="loading"><span class="spinner" /> 正在汇总…</span>
          </div>

          <template v-if="summary">
            <div class="cards">
              <div class="card">
                <span>请求次数</span>
                <strong>{{ formatNumber(summary.totals.requests) }}</strong>
                <em v-if="summary.totals.missing_usage">其中 {{ summary.totals.missing_usage }} 次未返回用量</em>
              </div>
              <div class="card">
                <span>输入 Token</span>
                <strong>{{ formatNumber(summary.totals.prompt_tokens) }}</strong>
              </div>
              <div class="card">
                <span>输出 Token</span>
                <strong>{{ formatNumber(summary.totals.completion_tokens) }}</strong>
              </div>
              <div class="card">
                <span>估算费用</span>
                <strong class="cost">{{ summary.totals.costs.length ? formatCosts(summary.totals.costs) : '无法估算' }}</strong>
                <em v-if="summary.totals.unknown_cost">另有 {{ summary.totals.unknown_cost }} 次缺少用量或单价</em>
              </div>
            </div>
            <p class="hint-line">DeepSeek Flash 与 V4 Pro 优先使用自定义价格，默认按高峰未命中缓存估算，不含联网搜索费。</p>

            <section class="block">
              <h3>按模型</h3>
              <div v-if="!summary.by_model.length" class="empty">所选周期内还没有已完成的回答。</div>
              <div v-else class="table-wrap">
                <table>
                  <thead>
                    <tr>
                      <th>模型</th>
                      <th class="num">请求</th>
                      <th class="num">输入</th>
                      <th class="num">输出</th>
                      <th class="num">估算费用</th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr v-for="row in summary.by_model" :key="row.key">
                      <td>
                        <span class="label-main">{{ row.label }}</span>
                        <span v-if="row.unknown_cost" class="label-sub">{{ row.unknown_cost }} 次无法估算</span>
                      </td>
                      <td class="num">{{ formatNumber(row.requests) }}</td>
                      <td class="num">{{ formatNumber(row.prompt_tokens) }}</td>
                      <td class="num">{{ formatNumber(row.completion_tokens) }}</td>
                      <td class="num">{{ costText(row) }}</td>
                    </tr>
                  </tbody>
                </table>
              </div>
            </section>

            <section class="block">
              <h3>按会话</h3>
              <div v-if="!summary.by_conversation.length" class="empty">所选周期内还没有可统计的会话。</div>
              <div v-else class="table-wrap">
                <table>
                  <thead>
                    <tr>
                      <th>会话</th>
                      <th class="num">请求</th>
                      <th class="num">合计 Token</th>
                      <th class="num">估算费用</th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr v-for="row in summary.by_conversation" :key="row.key">
                      <td>
                        <span class="label-main">{{ row.label }}</span>
                        <span v-if="row.missing_usage" class="label-sub">{{ row.missing_usage }} 次用量未提供</span>
                      </td>
                      <td class="num">{{ formatNumber(row.requests) }}</td>
                      <td class="num">{{ formatNumber(row.total_tokens) }}</td>
                      <td class="num">{{ costText(row) }}</td>
                    </tr>
                  </tbody>
                </table>
              </div>
            </section>

            <section class="block">
              <h3>按月份</h3>
              <div v-if="!summary.by_month.length" class="empty">暂无历史记录。</div>
              <div v-else class="table-wrap">
                <table>
                  <thead>
                    <tr>
                      <th>月份</th>
                      <th class="num">请求</th>
                      <th class="num">输入</th>
                      <th class="num">输出</th>
                      <th class="num">估算费用</th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr v-for="row in summary.by_month" :key="row.key">
                      <td>{{ row.label }}</td>
                      <td class="num">{{ formatNumber(row.requests) }}</td>
                      <td class="num">{{ formatNumber(row.prompt_tokens) }}</td>
                      <td class="num">{{ formatNumber(row.completion_tokens) }}</td>
                      <td class="num">{{ costText(row) }}</td>
                    </tr>
                  </tbody>
                </table>
              </div>
            </section>
          </template>

          <section class="block">
            <h3>模型单价</h3>
            <p class="block-note">
              按每百万 Token 填写输入与输出单价；保存后只影响之后生成的回答，每条回答会保留生成时的价格快照。不同币种分开汇总。
            </p>
            <div v-if="!models.length" class="empty">配置服务商或开始对话后，这里会列出可设置单价的模型。</div>
            <div v-else class="price-list">
              <div v-for="model in models" :key="modelKey(model.provider_id, model.model_id)" class="price-row">
                <div class="price-name">
                  <strong>{{ model.model_id }}</strong>
                  <span>{{ model.provider_name }}</span>
                </div>
                <label class="price-field">
                  <span>输入 / 百万</span>
                  <input
                    v-model="drafts[modelKey(model.provider_id, model.model_id)].input"
                    class="input"
                    type="number"
                    min="0"
                    step="0.01"
                    placeholder="未设置"
                  />
                </label>
                <label class="price-field">
                  <span>输出 / 百万</span>
                  <input
                    v-model="drafts[modelKey(model.provider_id, model.model_id)].output"
                    class="input"
                    type="number"
                    min="0"
                    step="0.01"
                    placeholder="未设置"
                  />
                </label>
                <label class="price-field currency">
                  <span>币种</span>
                  <select v-model="drafts[modelKey(model.provider_id, model.model_id)].currency" class="select">
                    <option value="CNY">CNY ¥</option>
                    <option value="USD">USD $</option>
                  </select>
                </label>
                <div class="price-actions">
                  <button
                    type="button"
                    class="btn small primary"
                    :disabled="savingKey === modelKey(model.provider_id, model.model_id)"
                    @click="savePrice(model)"
                  >
                    保存
                  </button>
                  <button v-if="model.price" type="button" class="btn small ghost" @click="clearPrice(model)">清除</button>
                </div>
              </div>
            </div>
          </section>

          <div class="foot-note">
            <CircleAlert :size="15" />
            <p>
              费用为按你填写单价的估算值，实际金额以服务商账单为准。服务商未返回用量、或模型未设置单价时显示「未提供 / 无法估算」，不会按 0 元计算。
              <template v-if="summary && summary.totals.costs.length">
                当前周期参考：{{ summary.totals.costs.map((c) => formatMoney(c.amount, c.currency)).join(' + ') }}。
              </template>
            </p>
          </div>
        </div>
      </section>
    </div>
  </Teleport>
</template>

<style scoped>
.usage-overlay {
  position: fixed;
  inset: 0;
  z-index: 2600;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 28px;
  background: var(--overlay);
  animation: fade-in 0.15s var(--ease);
}

.usage-panel {
  width: min(920px, 100%);
  height: min(760px, 90vh);
  display: flex;
  flex-direction: column;
  border-radius: 20px;
  border: 1px solid var(--border);
  background: var(--bg);
  box-shadow: var(--shadow);
  overflow: hidden;
  animation: rise-in 0.2s var(--ease);
}

.usage-head {
  flex: none;
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  padding: 20px 18px 16px 24px;
  border-bottom: 1px solid var(--border);
}

.usage-head h2 {
  font-size: 18px;
  font-weight: 650;
}

.usage-head p {
  margin-top: 3px;
  font-size: 12.5px;
  color: var(--text-2);
}

.usage-body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 18px 24px 24px;
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.usage-toolbar {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
}

.range {
  font-size: 12.5px;
  color: var(--text-3);
  font-variant-numeric: tabular-nums;
}

.loading {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12.5px;
  color: var(--text-3);
}

.cards {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 10px;
}

.card {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 12px 14px;
  border-radius: 13px;
  border: 1px solid var(--border);
  background: var(--bg-elevated);
  min-width: 0;
}

.card span {
  font-size: 12px;
  color: var(--text-3);
}

.card strong {
  font-size: 20px;
  font-weight: 650;
  line-height: 1.35;
  font-variant-numeric: tabular-nums;
  overflow-wrap: anywhere;
}

.card strong.cost {
  color: var(--accent);
  font-size: 18px;
}

.card em {
  font-style: normal;
  font-size: 11.5px;
  color: var(--warn);
  line-height: 1.5;
}

.block {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.block h3 {
  font-size: 14px;
  font-weight: 650;
}

.block-note {
  font-size: 12.5px;
  line-height: 1.65;
  color: var(--text-3);
}

.empty {
  padding: 14px;
  border-radius: 11px;
  border: 1px dashed var(--border-strong);
  background: var(--panel-2);
  font-size: 12.5px;
  color: var(--text-3);
}

.table-wrap {
  border: 1px solid var(--border);
  border-radius: 12px;
  overflow-x: auto;
  background: var(--bg-elevated);
}

table {
  width: 100%;
  border-collapse: collapse;
  font-size: 13px;
}

th,
td {
  padding: 9px 12px;
  text-align: left;
  border-bottom: 1px solid var(--border);
  vertical-align: top;
}

th {
  font-size: 12px;
  font-weight: 600;
  color: var(--text-3);
  background: var(--panel-2);
  white-space: nowrap;
}

tr:last-child td {
  border-bottom: none;
}

.num {
  text-align: right;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.label-main {
  display: block;
  color: var(--text);
  overflow-wrap: anywhere;
}

.label-sub {
  display: block;
  font-size: 11.5px;
  color: var(--warn);
}

.price-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.price-row {
  display: grid;
  grid-template-columns: minmax(140px, 1.4fr) repeat(2, minmax(90px, 1fr)) 96px auto;
  gap: 10px;
  align-items: end;
  padding: 11px 12px;
  border-radius: 12px;
  border: 1px solid var(--border);
  background: var(--bg-elevated);
}

.price-name {
  display: flex;
  flex-direction: column;
  line-height: 1.45;
  min-width: 0;
}

.price-name strong {
  font-size: 13px;
  font-family: var(--font-mono);
  font-weight: 600;
  overflow-wrap: anywhere;
}

.price-name span {
  font-size: 11.5px;
  color: var(--text-3);
}

.price-field {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}

.price-field span {
  font-size: 11.5px;
  color: var(--text-3);
}

.price-field .input,
.price-field .select {
  height: 34px;
  font-size: 13px;
  padding: 0 8px;
}

.price-field .select {
  padding-right: 26px;
  background-position: calc(100% - 14px) 14px, calc(100% - 9px) 14px;
}

.price-actions {
  display: flex;
  gap: 6px;
  padding-bottom: 1px;
}

.foot-note {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 11px 13px;
  border-radius: 12px;
  background: var(--panel-2);
  border: 1px solid var(--border);
  color: var(--text-3);
  font-size: 12.5px;
  line-height: 1.65;
}

@media (max-width: 760px) {
  .usage-overlay {
    padding: 12px;
  }

  .cards {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .price-row {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .price-name {
    grid-column: 1 / -1;
  }

  .price-actions {
    grid-column: 1 / -1;
    justify-content: flex-end;
  }
}
</style>
