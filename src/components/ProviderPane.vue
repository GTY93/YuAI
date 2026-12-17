<script setup lang="ts">
import {
  ArrowLeft,
  Check,
  CircleAlert,
  CircleCheck,
  Eye,
  EyeOff,
  KeyRound,
  Plus,
  RefreshCw,
  Server,
  Trash2,
  Wifi,
  Zap,
} from '@lucide/vue'
import { computed, reactive, ref } from 'vue'
import { formatDateTime, presetLabel } from '@/lib/format'
import type { Preset, Provider, ProviderCaps, ProviderInput } from '@/lib/types'
import {
  askConfirm,
  deleteProvider,
  providerById,
  refreshModels,
  saveProvider,
  state,
  testConnection,
  testInference,
} from '@/stores/app'

function capsFor(preset: Preset): ProviderCaps {
  return {
    stream: true,
    stream_usage: preset !== 'custom',
    reasoning: preset === 'deepseek',
    temperature: preset !== 'custom',
    max_tokens: preset !== 'custom',
    temperature_value: null,
    max_tokens_value: null,
  }
}

const DEFAULT_URLS: Record<Preset, string> = {
  deepseek: 'https://api.deepseek.com',
  openai: 'https://api.openai.com/v1',
  custom: '',
}

const formOpen = ref(false)
const editingId = ref<string | null>(null)
const formError = ref('')
const saving = ref(false)
const refreshing = ref(false)
const testing = ref(false)
const testingInference = ref(false)
const showKey = ref(false)
const showAdvanced = ref(false)

const form = reactive({
  name: '',
  preset: 'deepseek' as Preset,
  base_url: DEFAULT_URLS.deepseek,
  model_id: '',
  api_key: '',
  caps: capsFor('deepseek'),
  hostConfirm: false,
})

const editing = computed<Provider | undefined>(() => providerById(editingId.value))
const availableModels = computed(() => editing.value?.models ?? [])
const keyRequired = computed(() => {
  if (!editing.value) return true
  return hostChanged.value
})

function parseHost(value: string): string {
  try {
    const text = value.trim().includes('://') ? value.trim() : `https://${value.trim()}`
    return new URL(text).host.toLowerCase()
  } catch {
    return ''
  }
}

const hostChanged = computed(() => {
  const current = editing.value
  if (!current) return false
  const before = parseHost(current.base_url)
  const after = parseHost(form.base_url)
  return Boolean(before && after && before !== after)
})

const testResult = computed(() => editing.value?.last_check ?? null)

function resetForm(provider?: Provider) {
  formError.value = ''
  showKey.value = false
  showAdvanced.value = false
  form.hostConfirm = false
  form.api_key = ''
  if (provider) {
    editingId.value = provider.id
    form.name = provider.name
    form.preset = provider.preset
    form.base_url = provider.base_url
    form.model_id = provider.model_id
    form.caps = { ...capsFor(provider.preset), ...provider.caps }
  } else {
    editingId.value = null
    form.name = 'DeepSeek'
    form.preset = 'deepseek'
    form.base_url = DEFAULT_URLS.deepseek
    form.model_id = ''
    form.caps = capsFor('deepseek')
  }
  formOpen.value = true
}

function closeForm() {
  formOpen.value = false
  editingId.value = null
  formError.value = ''
}

function selectPreset(preset: Preset) {
  const previousDefault = DEFAULT_URLS[form.preset]
  form.preset = preset
  if (!form.base_url.trim() || form.base_url.trim() === previousDefault) {
    form.base_url = DEFAULT_URLS[preset]
  }
  form.caps = capsFor(preset)
  if (!editingId.value || form.name === presetLabel(form.preset)) {
    form.name = preset === 'deepseek' ? 'DeepSeek' : preset === 'openai' ? 'OpenAI' : '自定义服务商'
  }
}

function validate(): string {
  if (!form.base_url.trim()) return '请填写 Base URL。'
  if (form.preset === 'custom' && !/^https?:\/\//i.test(form.base_url.trim())) {
    return 'Base URL 需要以 https:// 开头（本机回环地址可用 http://）。'
  }
  if (!form.model_id.trim()) return '请填写模型 ID，或刷新模型列表后选择。'
  if (keyRequired.value && !form.api_key.trim()) {
    return hostChanged.value ? '更换服务商主机后必须重新录入 API Key。' : '请填写 API Key。'
  }
  if (hostChanged.value && !form.hostConfirm) return '请先勾选确认更换服务商主机。'
  return ''
}

function numericOrNull(value: unknown): number | null {
  if (value === '' || value === null || value === undefined) return null
  const parsed = Number(value)
  return Number.isFinite(parsed) ? parsed : null
}

async function submit() {
  const problem = validate()
  if (problem) {
    formError.value = problem
    return
  }
  formError.value = ''
  saving.value = true
  const input: ProviderInput = {
    id: editingId.value,
    name: form.name.trim(),
    preset: form.preset,
    base_url: form.base_url.trim(),
    model_id: form.model_id.trim(),
    api_key: form.api_key.trim() ? form.api_key.trim() : null,
    caps: {
      ...form.caps,
      temperature_value: numericOrNull(form.caps.temperature_value),
      max_tokens_value: numericOrNull(form.caps.max_tokens_value),
    },
    allow_host_change: hostChanged.value && form.hostConfirm,
  }
  try {
    const provider = await saveProvider(input)
    if (provider) {
      closeForm()
    }
  } finally {
    saving.value = false
  }
}

async function onRefreshModels() {
  if (!editingId.value) return
  refreshing.value = true
  try {
    const models = await refreshModels(editingId.value)
    if (models?.length && !models.includes(form.model_id)) {
      form.model_id = models[0]
    }
  } finally {
    refreshing.value = false
  }
}

async function onTest() {
  if (!editingId.value) return
  testing.value = true
  try {
    await testConnection(editingId.value)
  } finally {
    testing.value = false
  }
}

async function onTestInference() {
  const provider = editing.value
  if (!provider) return
  const choice = await askConfirm({
    title: '发送一条测试消息',
    body: '这会向服务商真实发送一条很短的对话消息（最多 16 个输出 Token），可能产生少量费用。',
    detail: '仅在本次确认后发送一次，不会保存为对话记录。',
    buttons: [
      { label: '确认发送并测试', value: 'go', kind: 'primary' },
      { label: '取消', value: 'cancel', kind: 'ghost' },
    ],
  })
  if (choice !== 'go') return
  testingInference.value = true
  try {
    await testInference(provider.id)
  } finally {
    testingInference.value = false
  }
}

async function onDelete(provider: Provider) {
  await deleteProvider(provider)
  if (editingId.value === provider.id) closeForm()
}

function statusBadgeClass(status?: string) {
  if (status === 'ok') return 'ok'
  if (status === 'auth') return 'danger'
  if (status === 'model_missing') return 'warn'
  return 'danger'
}

function statusLabel(status?: string) {
  switch (status) {
    case 'ok':
      return '连接正常'
    case 'auth':
      return '鉴权失败'
    case 'network':
      return '网络不可达'
    case 'model_missing':
      return '模型不在列表中'
    default:
      return '连接异常'
  }
}
</script>

<template>
  <div class="pane">
    <!-- 服务商列表 -->
    <template v-if="!formOpen">
      <div class="pane-intro">
        <p>每个服务商只保存非敏感配置；API Key 单独存放在 Windows 凭据管理器，界面只显示掩码。</p>
        <button type="button" class="btn primary small" @click="resetForm()">
          <Plus :size="15" />
          添加服务商
        </button>
      </div>

      <p v-if="!state.providers.length" class="empty-box">
        还没有服务商。点击「添加服务商」，填写 Base URL、API Key 与模型 ID 即可开始对话。
      </p>

      <ul class="provider-list">
        <li v-for="provider in state.providers" :key="provider.id" class="provider-card">
          <div class="provider-top">
            <div class="provider-title">
              <span class="provider-icon"><Server :size="18" /></span>
              <div class="provider-name">
                <strong>{{ provider.name }}</strong>
                <span class="provider-sub">{{ presetLabel(provider.preset) }} · {{ provider.base_url }}</span>
              </div>
            </div>
            <span v-if="provider.last_check" class="badge" :class="statusBadgeClass(provider.last_check.status)">
              {{ statusLabel(provider.last_check.status) }}
            </span>
            <span v-else class="badge muted">尚未测试</span>
          </div>

          <dl class="provider-meta">
            <div>
              <dt>当前模型</dt>
              <dd class="mono">{{ provider.model_id }}</dd>
            </div>
            <div>
              <dt>API Key</dt>
              <dd>
                <span v-if="provider.key_configured" class="key-pill"><KeyRound :size="12" /> {{ provider.key_masked || '已配置' }}</span>
                <span v-else class="key-missing"><CircleAlert :size="13" /> 未配置，无法发送消息</span>
              </dd>
            </div>
            <div v-if="provider.last_checked_at">
              <dt>上次测试</dt>
              <dd>{{ formatDateTime(provider.last_checked_at) }}</dd>
            </div>
          </dl>

          <p v-if="provider.last_check" class="check-line" :class="provider.last_check.status">
            {{ provider.last_check.message }}
            <span v-if="provider.last_check.latency_ms != null">（{{ provider.last_check.latency_ms }} ms）</span>
          </p>

          <div class="provider-actions">
            <button type="button" class="btn small" @click="resetForm(provider)">编辑</button>
            <button type="button" class="btn small" @click="testConnection(provider.id)">
              <Wifi :size="14" />
              测试连接
            </button>
            <button type="button" class="btn small ghost danger-text" @click="onDelete(provider)">
              <Trash2 :size="14" />
              删除
            </button>
          </div>
        </li>
      </ul>

      <div class="tip-box">
        <strong>关于预设</strong>
        <p>
          DeepSeek 默认地址为 <code>https://api.deepseek.com</code>，OpenAI 默认地址为 <code>https://api.openai.com/v1</code>。
          自定义接口会原样保留你填写的路径前缀，不会重复拼接 <code>/v1</code> 或 <code>/chat/completions</code>。
        </p>
      </div>
    </template>

    <!-- 添加 / 编辑表单 -->
    <template v-else>
      <div class="form-head">
        <button type="button" class="btn ghost small" @click="closeForm">
          <ArrowLeft :size="15" />
          返回列表
        </button>
        <h3>{{ editingId ? `编辑「${editing?.name ?? ''}」` : '添加服务商' }}</h3>
      </div>

      <form class="form" novalidate @submit.prevent="submit">
        <div class="field">
          <span class="field-label">服务商类型</span>
          <div class="preset-grid" role="radiogroup" aria-label="服务商类型">
            <button
              v-for="item in (['deepseek', 'openai', 'custom'] as Preset[])"
              :key="item"
              type="button"
              class="preset-card"
              :class="{ selected: form.preset === item }"
              role="radio"
              :aria-checked="form.preset === item"
              @click="selectPreset(item)"
            >
              <strong>{{ item === 'deepseek' ? 'DeepSeek' : item === 'openai' ? 'OpenAI' : '自定义接口' }}</strong>
              <span>{{
                item === 'deepseek'
                  ? '官方地址，无需填写 /v1'
                  : item === 'openai'
                    ? '官方地址，包含 /v1 前缀'
                    : '任意 OpenAI Chat Completions 兼容接口'
              }}</span>
            </button>
          </div>
        </div>

        <div class="grid-2">
          <label class="field">
            <span class="field-label">显示名称</span>
            <input v-model="form.name" class="input" type="text" maxlength="40" placeholder="例如：DeepSeek 主力" />
          </label>
          <label class="field">
            <span class="field-label">模型 ID</span>
            <div class="input-with-action">
              <input
                v-model="form.model_id"
                class="input mono"
                type="text"
                list="yuai-model-options"
                placeholder="例如 deepseek-flash"
                autocomplete="off"
                spellcheck="false"
              />
              <button
                type="button"
                class="btn small"
                :disabled="!editingId || refreshing"
                :title="editingId ? '从服务商拉取模型列表' : '保存后可刷新模型列表'"
                @click="onRefreshModels"
              >
                <RefreshCw :size="14" :class="{ spinning: refreshing }" />
                刷新
              </button>
            </div>
            <datalist id="yuai-model-options">
              <option v-for="model in availableModels" :key="model" :value="model" />
            </datalist>
            <span class="field-hint">
              {{ availableModels.length ? `已缓存 ${availableModels.length} 个模型，可直接选择或手动填写。` : '列表刷新失败也可以直接手动填写模型 ID。' }}
            </span>
          </label>
        </div>

        <label class="field">
          <span class="field-label">
            Base URL
            <span class="field-hint inline">只接受 HTTPS；本机回环测试地址可用 HTTP</span>
          </span>
          <input
            v-model="form.base_url"
            class="input mono"
            :class="{ invalid: formError.includes('Base URL') }"
            type="url"
            placeholder="https://api.deepseek.com 或 https://gateway.example.com/openai/v1"
            autocomplete="off"
            spellcheck="false"
          />
        </label>

        <div class="field">
          <span class="field-label">
            API Key
            <span v-if="editing?.key_configured && !hostChanged" class="badge ok">已保存 {{ editing?.key_masked }}</span>
          </span>
          <div class="key-field">
            <KeyRound :size="15" class="key-icon" />
            <input
              v-model="form.api_key"
              class="input key-input"
              :type="showKey ? 'text' : 'password'"
              :placeholder="
                editing?.key_configured && !hostChanged
                  ? '已保存，留空表示不修改'
                  : hostChanged
                    ? '更换主机后必须重新录入 API Key'
                    : '粘贴你的 API Key'
              "
              autocomplete="new-password"
              spellcheck="false"
              aria-label="API Key"
            />
            <button
              type="button"
              class="key-toggle"
              :title="showKey ? '隐藏密钥' : '显示密钥'"
              :aria-label="showKey ? '隐藏密钥' : '显示密钥'"
              @click="showKey = !showKey"
            >
              <EyeOff v-if="showKey" :size="16" />
              <Eye v-else :size="16" />
            </button>
          </div>
          <span class="field-hint">密钥只写入 Windows 凭据管理器，不会出现在数据库、导出、备份、日志或错误弹窗中。</span>
        </div>

        <div v-if="hostChanged" class="warn-box">
          <strong>即将更换服务商主机：{{ parseHost(editing?.base_url ?? '') }} → {{ parseHost(form.base_url) }}</strong>
          <p>原密钥只对旧主机有效，YuAI 不会把它发送到新的主机。请重新录入 API Key，并确认下面的选项。</p>
          <label class="check-line-label">
            <input v-model="form.hostConfirm" type="checkbox" />
            我确认更换主机，并已重新录入该主机的 API Key
          </label>
        </div>

        <button type="button" class="advanced-toggle" :aria-expanded="showAdvanced" @click="showAdvanced = !showAdvanced">
          {{ showAdvanced ? '收起高级参数' : '高级参数与能力开关' }}
        </button>

        <div v-if="showAdvanced" class="advanced">
          <p class="field-hint">
            只有勾选的能力才会出现在请求体里；服务商不支持的参数不会被发送。
          </p>
          <label class="check-row">
            <input v-model="form.caps.stream" type="checkbox" />
            <span><strong>流式输出</strong><em>使用 SSE 逐段显示回复</em></span>
          </label>
          <label class="check-row">
            <input v-model="form.caps.stream_usage" type="checkbox" />
            <span><strong>请求用量统计</strong><em>流式请求时附加 stream_options.include_usage</em></span>
          </label>
          <label class="check-row">
            <input v-model="form.caps.reasoning" type="checkbox" />
            <span><strong>解析推理摘要</strong><em>仅当服务商返回 reasoning_content 时显示折叠区</em></span>
          </label>
          <div class="grid-2">
            <div class="field">
              <label class="field-label">
                <span><input v-model="form.caps.temperature" type="checkbox" class="inline-check" /> 发送温度</span>
              </label>
              <input
                v-model.number="form.caps.temperature_value"
                class="input"
                type="number"
                min="0"
                max="2"
                step="0.1"
                placeholder="留空则不发送"
                :disabled="!form.caps.temperature"
              />
            </div>
            <div class="field">
              <label class="field-label">
                <span><input v-model="form.caps.max_tokens" type="checkbox" class="inline-check" /> 发送最大输出 Token</span>
              </label>
              <input
                v-model.number="form.caps.max_tokens_value"
                class="input"
                type="number"
                min="1"
                max="200000"
                step="1"
                placeholder="留空则不发送"
                :disabled="!form.caps.max_tokens"
              />
            </div>
          </div>
        </div>

        <p v-if="formError" class="form-error" role="alert">
          <CircleAlert :size="15" />
          {{ formError }}
        </p>

        <div class="form-actions">
          <button type="submit" class="btn primary" :disabled="saving">
            <span v-if="saving" class="spinner" />
            {{ saving ? '保存中…' : '保存' }}
          </button>
          <button type="button" class="btn" :disabled="!editingId || testing" :title="editingId ? '先请求模型列表验证连通与鉴权' : '保存后可测试连接'" @click="onTest">
            <span v-if="testing" class="spinner" />
            <Wifi v-else :size="15" />
            测试连接
          </button>
          <button
            type="button"
            class="btn ghost"
            :disabled="!editingId || testingInference"
            :title="editingId ? '发送一条很短的测试消息，可能产生少量费用' : '保存后可测试推理'"
            @click="onTestInference"
          >
            <span v-if="testingInference" class="spinner" />
            <Zap v-else :size="15" />
            测试推理（可能计费）
          </button>
        </div>

        <div v-if="testResult" class="result-card" :class="testResult.status">
          <div class="result-head">
            <CircleCheck v-if="testResult.status === 'ok'" :size="17" />
            <CircleAlert v-else :size="17" />
            <strong>{{ statusLabel(testResult.status) }}</strong>
            <span class="result-time">{{ formatDateTime(testResult.checked_at) }}</span>
          </div>
          <p>{{ testResult.message }}</p>
          <p v-if="testResult.hint" class="result-hint">{{ testResult.hint }}</p>
        </div>

        <div class="form-note">
          <Check :size="14" />
          <span>连接测试只请求模型列表，不消耗对话 Token；「测试推理」会发送一条简短消息，需要你主动确认。</span>
        </div>
      </form>
    </template>
  </div>
</template>

<style scoped>
.pane {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.pane-intro {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
}

.pane-intro p {
  font-size: 13.5px;
  line-height: 1.7;
  color: var(--text-2);
  max-width: 520px;
}

.empty-box {
  padding: 22px 18px;
  border-radius: 12px;
  border: 1px dashed var(--border-strong);
  background: var(--panel-2);
  font-size: 13.5px;
  color: var(--text-2);
  line-height: 1.7;
}

.provider-list {
  list-style: none;
  padding: 0;
  margin: 0;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.provider-card {
  padding: 14px 16px 12px;
  border-radius: 14px;
  border: 1px solid var(--border);
  background: var(--bg);
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.provider-top {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
}

.provider-title {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.provider-icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 36px;
  height: 36px;
  border-radius: 10px;
  background: var(--accent-soft);
  color: var(--accent);
  flex: none;
}

.provider-name {
  display: flex;
  flex-direction: column;
  min-width: 0;
  line-height: 1.4;
}

.provider-name strong {
  font-size: 15px;
  font-weight: 650;
}

.provider-sub {
  font-size: 12px;
  color: var(--text-3);
  font-family: var(--font-mono);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 420px;
}

.provider-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 6px 26px;
  margin: 0;
}

.provider-meta div {
  display: flex;
  align-items: baseline;
  gap: 8px;
  min-width: 0;
}

.provider-meta dt {
  font-size: 12px;
  color: var(--text-3);
  flex: none;
}

.provider-meta dd {
  margin: 0;
  font-size: 13px;
  color: var(--text);
  min-width: 0;
  overflow-wrap: anywhere;
}

.mono {
  font-family: var(--font-mono);
}

.key-pill {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-family: var(--font-mono);
  font-size: 12.5px;
  color: var(--text-2);
}

.key-missing {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 12.5px;
  color: var(--warn);
}

.check-line {
  font-size: 12.5px;
  line-height: 1.6;
  color: var(--text-2);
}

.check-line.ok {
  color: var(--accent);
}

.check-line.auth,
.check-line.error {
  color: var(--danger);
}

.check-line.network,
.check-line.model_missing {
  color: var(--warn);
}

.provider-actions {
  display: flex;
  gap: 8px;
  flex-wrap: wrap;
}

.danger-text {
  color: var(--danger) !important;
}

.danger-text:hover {
  background: var(--danger-soft) !important;
}

.tip-box {
  padding: 12px 14px;
  border-radius: 12px;
  background: var(--panel-2);
  border: 1px solid var(--border);
  font-size: 12.5px;
  line-height: 1.7;
  color: var(--text-2);
}

.tip-box strong {
  display: block;
  font-size: 13px;
  color: var(--text);
  margin-bottom: 2px;
}

.tip-box code,
.form-note code {
  font-family: var(--font-mono);
  font-size: 0.95em;
  padding: 1px 5px;
  border-radius: 5px;
  background: var(--panel);
  border: 1px solid var(--border);
}

/* ------------------------------------------------------------------- form */

.form-head {
  display: flex;
  align-items: center;
  gap: 10px;
}

.form-head h3 {
  font-size: 15px;
  font-weight: 650;
}

.form {
  display: flex;
  flex-direction: column;
  gap: 16px;
  max-width: 640px;
}

.preset-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
}

.preset-card {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 10px 12px;
  border-radius: 11px;
  border: 1px solid var(--border);
  background: var(--bg);
  text-align: left;
  transition: border-color 0.16s var(--ease), background-color 0.16s var(--ease);
}

.preset-card strong {
  font-size: 13.5px;
  font-weight: 600;
}

.preset-card span {
  font-size: 11.5px;
  line-height: 1.5;
  color: var(--text-3);
}

.preset-card:hover {
  border-color: var(--border-strong);
}

.preset-card.selected {
  border-color: var(--accent);
  background: var(--accent-soft);
}

.preset-card.selected strong {
  color: var(--accent);
}

.grid-2 {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  gap: 12px;
}

.input-with-action {
  display: flex;
  gap: 8px;
}

.input-with-action .input {
  flex: 1;
  min-width: 0;
}

.input-with-action .btn {
  flex: none;
  height: 40px;
}

.field-hint.inline {
  font-weight: 400;
  font-size: 12px;
  color: var(--text-3);
}

.key-field {
  position: relative;
  display: flex;
  align-items: center;
}

.key-icon {
  position: absolute;
  left: 12px;
  color: var(--text-3);
  pointer-events: none;
}

.key-input {
  padding-left: 34px;
  padding-right: 40px;
  font-family: var(--font-mono);
  letter-spacing: 0.02em;
}

.key-toggle {
  position: absolute;
  right: 4px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  border-radius: 8px;
  color: var(--text-3);
}

.key-toggle:hover {
  background: var(--panel-hover);
  color: var(--text);
}

.warn-box {
  padding: 12px 14px;
  border-radius: 12px;
  background: var(--warn-soft);
  border: 1px solid color-mix(in srgb, var(--warn) 35%, transparent);
  font-size: 13px;
  line-height: 1.65;
  color: var(--text);
}

.warn-box strong {
  display: block;
  color: var(--warn);
  font-size: 13px;
  overflow-wrap: anywhere;
}

.warn-box p {
  margin: 4px 0 8px;
  color: var(--text-2);
}

.check-line-label {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  font-size: 13px;
  cursor: pointer;
}

.check-line-label input {
  margin-top: 4px;
  accent-color: var(--accent);
}

.advanced-toggle {
  align-self: flex-start;
  font-size: 13px;
  color: var(--accent);
  padding: 2px 0;
}

.advanced-toggle:hover {
  text-decoration: underline;
}

.advanced {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 14px;
  border-radius: 12px;
  background: var(--panel-2);
  border: 1px solid var(--border);
}

.check-row {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  cursor: pointer;
}

.check-row input {
  margin-top: 4px;
  accent-color: var(--accent);
}

.check-row span {
  display: flex;
  flex-direction: column;
  line-height: 1.5;
}

.check-row strong {
  font-size: 13.5px;
  font-weight: 600;
}

.check-row em {
  font-style: normal;
  font-size: 12px;
  color: var(--text-3);
}

.inline-check {
  accent-color: var(--accent);
  margin-right: 4px;
}

.form-error {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  padding: 9px 12px;
  border-radius: 10px;
  background: var(--danger-soft);
  color: var(--danger);
  font-size: 13px;
  line-height: 1.6;
}

.form-actions {
  display: flex;
  gap: 8px;
  flex-wrap: wrap;
  align-items: center;
}

.result-card {
  padding: 11px 14px;
  border-radius: 12px;
  border: 1px solid var(--border);
  background: var(--bg);
  font-size: 13px;
  line-height: 1.65;
  color: var(--text-2);
}

.result-head {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-bottom: 2px;
  color: var(--text-3);
}

.result-card.ok .result-head {
  color: var(--accent);
}

.result-card.auth .result-head,
.result-card.error .result-head {
  color: var(--danger);
}

.result-card.network .result-head,
.result-card.model_missing .result-head {
  color: var(--warn);
}

.result-time {
  margin-left: auto;
  font-size: 11.5px;
  color: var(--text-3);
}

.result-hint {
  font-size: 12.5px;
  color: var(--text-3);
}

.form-note {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  font-size: 12.5px;
  line-height: 1.6;
  color: var(--text-3);
}

@media (max-width: 720px) {
  .preset-grid,
  .grid-2 {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
