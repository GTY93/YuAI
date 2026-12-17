<script setup lang="ts">
import {
  Check,
  CircleAlert,
  Database,
  ExternalLink,
  HardDrive,
  Info,
  MessageSquare,
  Monitor,
  Moon,
  Network,
  Palette,
  RefreshCw,
  Server,
  ShieldCheck,
  Sun,
  Trash2,
  X,
} from '@lucide/vue'
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import ProviderPane from '@/components/ProviderPane.vue'
import { invoke, openExternal } from '@/lib/bridge'
import { formatBytes, formatNumber } from '@/lib/format'
import type { ProxyMode, ThemeMode, UpdateInfo } from '@/lib/types'
import {
  askConfirm,
  backupDatabase,
  clearAllData,
  closeSettings,
  handleError,
  openUsage,
  refreshDataInfo,
  restoreDatabase,
  state,
  updateNetwork,
  updateSettings,
  type SettingsTab,
} from '@/stores/app'

const tabs: Array<{ id: SettingsTab; label: string; icon: typeof Server }> = [
  { id: 'providers', label: '服务商', icon: Server },
  { id: 'chat', label: '对话', icon: MessageSquare },
  { id: 'appearance', label: '外观', icon: Palette },
  { id: 'network', label: '网络', icon: Network },
  { id: 'data', label: '数据与隐私', icon: Database },
  { id: 'about', label: '关于', icon: Info },
]

const currentTab = computed(() => tabs.find((tab) => tab.id === state.settingsTab) ?? tabs[0])

// ------------------------------------------------------------------ 对话
const rounds = ref(state.settings.context_rounds)
watch(
  () => state.settings.context_rounds,
  (value) => {
    rounds.value = value
  },
)

async function saveRounds() {
  const parsed = Number(rounds.value)
  const clean = Number.isFinite(parsed) ? Math.max(0, Math.min(50, Math.round(parsed))) : 0
  rounds.value = clean
  if (clean !== state.settings.context_rounds) {
    await updateSettings({ context_rounds: clean })
  }
}

// ------------------------------------------------------------------ 外观
const themes: Array<{ id: ThemeMode; label: string; desc: string; icon: typeof Sun }> = [
  { id: 'system', label: '跟随系统', desc: '随 Windows 的浅色 / 深色设置自动切换', icon: Monitor },
  { id: 'light', label: '浅色', desc: '灰白底、墨蓝字、深青按钮', icon: Sun },
  { id: 'dark', label: '深色', desc: '深海蓝背景与青绿色强调', icon: Moon },
]

// ------------------------------------------------------------------ 网络
const netForm = reactive({
  mode: state.network.mode as ProxyMode,
  host: state.network.host,
  port: state.network.port,
  username: state.network.username,
  password: '',
})

watch(
  () => state.network,
  (network) => {
    netForm.mode = network.mode
    netForm.host = network.host
    netForm.port = network.port
    netForm.username = network.username
    netForm.password = ''
  },
  { deep: true },
)

const proxyModes: Array<{ id: ProxyMode; label: string; desc: string }> = [
  { id: 'direct', label: '直连', desc: '不经过任何代理，直接连接服务商。' },
  { id: 'system', label: '跟随系统代理', desc: '读取 Windows 的 Internet 代理设置或 HTTPS_PROXY 环境变量。' },
  { id: 'http', label: '手动 HTTP 代理', desc: 'HTTPS 请求通过 CONNECT 隧道转发。' },
  { id: 'socks5', label: '手动 SOCKS5 代理', desc: '域名交给代理解析（socks5h），适合远程 DNS 场景。' },
]

const needsProxyFields = computed(() => netForm.mode === 'http' || netForm.mode === 'socks5')

async function saveNetwork() {
  await updateNetwork({
    mode: netForm.mode,
    host: netForm.host,
    port: Number(netForm.port) || 0,
    username: netForm.username,
    password: netForm.password === '' ? null : netForm.password,
  })
  netForm.password = ''
}

// ------------------------------------------------------------------ 数据
const removeKeys = ref(true)

// ------------------------------------------------------------------ 关于
const updateChecking = ref(false)
const updateInfo = ref<UpdateInfo | null>(null)
const updateError = ref('')

async function checkUpdate() {
  updateChecking.value = true
  updateError.value = ''
  try {
    updateInfo.value = await invoke<UpdateInfo>('check_update')
  } catch (error) {
    updateInfo.value = null
    const payload = error as { message?: string; hint?: string }
    updateError.value = payload?.message || '检查更新失败，请稍后重试。'
  } finally {
    updateChecking.value = false
  }
}

async function openRelease() {
  const url = updateInfo.value?.url
  if (!url) return
  const choice = await askConfirm({
    title: '打开发布页面',
    body: url,
    detail: '将在系统默认浏览器中打开。YuAI 不会自动下载或安装更新。',
    buttons: [
      { label: '打开页面', value: 'open', kind: 'primary' },
      { label: '取消', value: 'cancel', kind: 'ghost' },
    ],
  })
  if (choice !== 'open') return
  try {
    await openExternal(url)
  } catch (error) {
    handleError(error, '无法打开浏览器')
  }
}

function onKeydown(event: KeyboardEvent) {
  // 确认弹窗或用量弹窗在最上层时，交给它们自己处理 Esc
  if (event.key !== 'Escape' || state.dialog || state.usageOpen) return
  if (state.settingsOpen) {
    event.stopPropagation()
    closeSettings()
  }
}

onMounted(() => {
  document.addEventListener('keydown', onKeydown, true)
  void refreshDataInfo()
})
onBeforeUnmount(() => document.removeEventListener('keydown', onKeydown, true))
</script>

<template>
  <Teleport to="body">
    <div class="settings-overlay" @click.self="closeSettings">
      <section class="settings-panel" role="dialog" aria-modal="true" aria-label="设置">
        <aside class="settings-nav">
          <div class="nav-title">设置</div>
          <button
            v-for="tab in tabs"
            :key="tab.id"
            type="button"
            class="nav-item"
            :class="{ active: state.settingsTab === tab.id }"
            :aria-current="state.settingsTab === tab.id ? 'page' : undefined"
            @click="state.settingsTab = tab.id"
          >
            <component :is="tab.icon" :size="17" />
            <span>{{ tab.label }}</span>
          </button>
          <div class="nav-foot">YuAI {{ state.version }}</div>
        </aside>

        <div class="settings-main">
          <header class="settings-head">
            <h2>{{ currentTab.label }}</h2>
            <button type="button" class="icon-btn" title="关闭设置（Esc）" aria-label="关闭设置" @click="closeSettings">
              <X :size="19" />
            </button>
          </header>

          <div class="settings-body">
            <ProviderPane v-if="state.settingsTab === 'providers'" />

            <!-- 对话 -->
            <div v-else-if="state.settingsTab === 'chat'" class="pane">
              <div class="row-card">
                <div class="row-text">
                  <strong>携带的上下文轮数</strong>
                  <p>0 表示不限制。设为 N 时，每次只发送最近 N 轮对话；发生裁剪时消息下方会提示，但不会修改本地历史。</p>
                </div>
                <div class="rounds-input">
                  <input
                    v-model.number="rounds"
                    class="input"
                    type="number"
                    min="0"
                    max="50"
                    step="1"
                    aria-label="上下文轮数"
                    @change="saveRounds"
                  />
                  <span>轮</span>
                </div>
              </div>

              <div class="row-card">
                <div class="row-text">
                  <strong>流式回复</strong>
                  <p>开启后逐段显示回复，可随时停止并保留已生成的内容。服务商未声明支持流式时自动改用非流式。</p>
                </div>
                <button
                  type="button"
                  class="switch"
                  role="switch"
                  :aria-checked="state.settings.streaming"
                  aria-label="流式回复"
                  @click="updateSettings({ streaming: !state.settings.streaming })"
                />
              </div>

              <div class="row-card">
                <div class="row-text">
                  <strong>显示推理摘要</strong>
                  <p>仅在服务商明确返回推理内容（如 DeepSeek 推理模型）时，在回答上方显示可折叠的推理摘要。</p>
                </div>
                <button
                  type="button"
                  class="switch"
                  role="switch"
                  :aria-checked="state.settings.show_reasoning"
                  aria-label="显示推理摘要"
                  @click="updateSettings({ show_reasoning: !state.settings.show_reasoning })"
                />
              </div>

              <div class="info-box">
                <strong>键盘快捷键</strong>
                <ul>
                  <li><kbd>Enter</kbd> 发送消息，<kbd>Shift</kbd> + <kbd>Enter</kbd> 换行</li>
                  <li>中文输入法组词、确认候选时按回车不会发送</li>
                  <li><kbd>Ctrl</kbd> + <kbd>N</kbd> 新建对话，<kbd>Ctrl</kbd> + <kbd>K</kbd> 搜索对话</li>
                  <li><kbd>Esc</kbd> 关闭弹窗或菜单</li>
                </ul>
              </div>

              <div class="info-box">
                <strong>单会话系统提示词</strong>
                <p>在右上角会话菜单中打开「系统提示词…」，可只为当前对话设置 system 消息；留空表示不使用。</p>
              </div>
            </div>

            <!-- 外观 -->
            <div v-else-if="state.settingsTab === 'appearance'" class="pane">
              <div class="theme-grid" role="radiogroup" aria-label="外观主题">
                <button
                  v-for="theme in themes"
                  :key="theme.id"
                  type="button"
                  class="theme-card"
                  :class="{ selected: state.settings.theme === theme.id }"
                  role="radio"
                  :aria-checked="state.settings.theme === theme.id"
                  @click="updateSettings({ theme: theme.id })"
                >
                  <span class="theme-swatch" :class="theme.id">
                    <span class="swatch-side" />
                    <span class="swatch-main">
                      <i />
                      <i />
                    </span>
                  </span>
                  <span class="theme-text">
                    <strong><component :is="theme.icon" :size="15" /> {{ theme.label }}</strong>
                    <em>{{ theme.desc }}</em>
                  </span>
                  <Check v-if="state.settings.theme === theme.id" :size="16" class="theme-check" />
                </button>
              </div>

              <div class="row-card">
                <div class="row-text">
                  <strong>加载远程图片</strong>
                  <p>默认不加载对话中的远程图片，避免向第三方暴露 IP 与阅读行为。开启后仅加载 HTTPS 图片，且不发送 Referer。</p>
                </div>
                <button
                  type="button"
                  class="switch"
                  role="switch"
                  :aria-checked="state.settings.load_remote_images"
                  aria-label="加载远程图片"
                  @click="updateSettings({ load_remote_images: !state.settings.load_remote_images })"
                />
              </div>

              <div class="info-box">
                <strong>版式</strong>
                <p>正文 16px、行高 1.7，优先使用系统中文字体；正文宽度上限 820px，窗口缩放至 100% / 125% / 150% 时布局保持可用。</p>
              </div>
            </div>

            <!-- 网络 -->
            <div v-else-if="state.settingsTab === 'network'" class="pane">
              <div class="mode-list" role="radiogroup" aria-label="网络模式">
                <button
                  v-for="mode in proxyModes"
                  :key="mode.id"
                  type="button"
                  class="mode-item"
                  :class="{ selected: netForm.mode === mode.id }"
                  role="radio"
                  :aria-checked="netForm.mode === mode.id"
                  @click="netForm.mode = mode.id"
                >
                  <span class="radio-dot" />
                  <span class="mode-text">
                    <strong>{{ mode.label }}</strong>
                    <em>{{ mode.desc }}</em>
                  </span>
                </button>
              </div>

              <div v-if="needsProxyFields" class="proxy-fields">
                <div class="grid-2">
                  <label class="field">
                    <span class="field-label">代理主机</span>
                    <input v-model="netForm.host" class="input mono" type="text" placeholder="127.0.0.1" autocomplete="off" spellcheck="false" />
                  </label>
                  <label class="field">
                    <span class="field-label">端口</span>
                    <input v-model.number="netForm.port" class="input" type="number" min="1" max="65535" placeholder="7890" />
                  </label>
                </div>
                <div class="grid-2">
                  <label class="field">
                    <span class="field-label">用户名（可选）</span>
                    <input v-model="netForm.username" class="input" type="text" placeholder="代理认证用户名" autocomplete="off" spellcheck="false" />
                  </label>
                  <label class="field">
                    <span class="field-label">密码（可选）</span>
                    <input
                      v-model="netForm.password"
                      class="input"
                      type="password"
                      :placeholder="state.network.has_password ? '已保存，留空表示不修改' : '保存在 Windows 凭据管理器'"
                      autocomplete="new-password"
                    />
                  </label>
                </div>
              </div>

              <p class="hint-line"><ShieldCheck :size="14" /> 代理密码单独保存在 Windows 凭据管理器中，不会写入数据库或日志。</p>
              <p class="hint-line warn"><CircleAlert :size="14" /> 代理失败时不会自动切换为直连，以免在不知情的情况下暴露真实 IP。</p>

              <div class="pane-actions">
                <button type="button" class="btn primary" @click="saveNetwork">保存网络设置</button>
              </div>
            </div>

            <!-- 数据与隐私 -->
            <div v-else-if="state.settingsTab === 'data'" class="pane">
              <div class="stat-grid">
                <div class="stat">
                  <span>数据库文件</span>
                  <strong class="path" :title="state.dataInfo?.db_path">{{ state.dataInfo?.db_path ?? state.appDataDir }}</strong>
                </div>
                <div class="stat">
                  <span>占用空间</span>
                  <strong>{{ formatBytes(state.dataInfo?.size_bytes ?? 0) }}</strong>
                </div>
                <div class="stat">
                  <span>会话 / 消息</span>
                  <strong>{{ formatNumber(state.dataInfo?.conversations ?? 0) }} / {{ formatNumber(state.dataInfo?.messages ?? 0) }}</strong>
                </div>
                <div class="stat">
                  <span>服务商配置</span>
                  <strong>{{ state.dataInfo?.providers ?? 0 }} 个</strong>
                </div>
              </div>

              <div class="action-row">
                <button type="button" class="btn" @click="backupDatabase">
                  <HardDrive :size="15" />
                  导出备份快照
                </button>
                <button type="button" class="btn" @click="restoreDatabase">
                  <RefreshCw :size="15" />
                  从备份恢复
                </button>
                <button type="button" class="btn" @click="openUsage">
                  查看用量统计
                </button>
              </div>

              <div class="info-box">
                <strong>备份说明</strong>
                <p>
                  备份使用 SQLite 一致性快照，包含会话、消息版本、草稿、服务商非敏感配置与单价设置，不包含任何 API Key。
                  恢复前会校验文件格式、数据结构版本与完整性，并自动保留一份恢复前的副本；换电脑恢复后需要重新配置密钥。
                </p>
              </div>

              <div class="danger-zone">
                <div class="danger-text">
                  <strong>清空全部本地数据</strong>
                  <p>删除所有对话、消息、服务商配置、单价与用量记录，无法恢复。建议先导出备份。</p>
                  <label class="check-line-label">
                    <input v-model="removeKeys" type="checkbox" />
                    同时删除 Windows 凭据管理器中的 API Key 与代理密码
                  </label>
                </div>
                <button type="button" class="btn danger small" @click="clearAllData(removeKeys)">
                  <Trash2 :size="14" />
                  清空数据
                </button>
              </div>

              <div class="info-box">
                <strong>隐私说明</strong>
                <ul>
                  <li>聊天历史默认保存在本机 SQLite，未提供数据库级加密，请自行保护 Windows 账户与磁盘。</li>
                  <li>发送消息时，正文与你选择携带的上下文会传给当前配置的服务商。</li>
                  <li>默认不启用遥测、不上传历史、不联网生成标题；标题取自首条消息。</li>
                  <li>API Key 只保存在 Windows 凭据管理器，按随机配置 ID 隔离，界面只显示掩码。</li>
                </ul>
              </div>
            </div>

            <!-- 关于 -->
            <div v-else class="pane about">
              <div class="about-head">
                <img src="@/assets/brand/yuai-mark.png" alt="YuAI 标识" width="64" height="64" />
                <div>
                  <h3>YuAI</h3>
                  <p>宇见智能 · Windows 桌面客户端</p>
                  <span class="badge">版本 {{ state.version }}</span>
                  <span class="badge warn">{{ state.signatureStatus }}</span>
                </div>
              </div>

              <div class="update-card">
                <div class="update-text">
                  <strong>手动检查更新</strong>
                  <p>仅在你点击时访问更新地址；发现新版本会给出发布页链接，不会自动下载或安装。</p>
                </div>
                <button type="button" class="btn" :disabled="updateChecking" @click="checkUpdate">
                  <span v-if="updateChecking" class="spinner" />
                  <RefreshCw v-else :size="15" />
                  {{ updateChecking ? '检查中…' : '检查更新' }}
                </button>
              </div>

              <div v-if="updateError" class="update-result error">
                <CircleAlert :size="16" />
                <span>{{ updateError }}</span>
              </div>
              <div v-else-if="updateInfo" class="update-result" :class="{ fresh: !updateInfo.has_update }">
                <template v-if="updateInfo.has_update">
                  <div>
                    <strong>发现新版本 {{ updateInfo.latest }}</strong>
                    <p>当前版本 {{ updateInfo.current }}。请前往发布页查看说明并手动下载安装。</p>
                  </div>
                  <button v-if="updateInfo.url" type="button" class="btn primary small" @click="openRelease">
                    打开发布页
                    <ExternalLink :size="13" />
                  </button>
                </template>
                <template v-else>
                  <Check :size="16" />
                  <span>已是最新版本（{{ updateInfo.current }}）</span>
                </template>
              </div>

              <div class="info-box">
                <strong>当前版本范围</strong>
                <p>
                  1.0.0-alpha.1 聚焦文字对话：支持 DeepSeek、OpenAI 预设与自定义 OpenAI Chat Completions 兼容接口，多轮上下文、流式与非流式回复、停止与重新生成、本地历史与用量统计。
                  Claude / Gemini 原生接口、图片与文件、截图提问、划词翻译、WebDAV 与移动端客户端不在本版本范围内。
                </p>
              </div>

              <div class="info-box">
                <strong>技术栈</strong>
                <p>Tauri 2 · Vue 3 · TypeScript · Vite · Rust · SQLite。界面只加载本地资源，不启动本地 HTTP 服务。</p>
              </div>
            </div>
          </div>
        </div>
      </section>
    </div>
  </Teleport>
</template>

<style scoped>
.settings-overlay {
  position: fixed;
  inset: 0;
  z-index: 2500;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 28px;
  background: var(--overlay);
  animation: fade-in 0.15s var(--ease);
}

.settings-panel {
  width: min(980px, 100%);
  height: min(720px, 88vh);
  display: flex;
  border-radius: 20px;
  border: 1px solid var(--border);
  background: var(--bg);
  box-shadow: var(--shadow);
  overflow: hidden;
  animation: rise-in 0.2s var(--ease);
}

.settings-nav {
  width: 188px;
  flex: none;
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 20px 10px 14px;
  background: var(--sidebar);
  border-right: 1px solid var(--border);
}

.nav-title {
  padding: 0 10px 12px;
  font-size: 13px;
  font-weight: 700;
  letter-spacing: 0.08em;
  color: var(--text-3);
}

.nav-item {
  display: flex;
  align-items: center;
  gap: 9px;
  height: 38px;
  padding: 0 10px;
  border-radius: 9px;
  font-size: 13.5px;
  color: var(--text-2);
  text-align: left;
  transition: background-color 0.14s var(--ease), color 0.14s var(--ease);
}

.nav-item:hover {
  background: var(--panel-hover);
  color: var(--text);
}

.nav-item.active {
  background: var(--panel);
  color: var(--accent);
  font-weight: 600;
  box-shadow: inset 0 0 0 1px var(--border);
}

.nav-foot {
  margin-top: auto;
  padding: 10px;
  font-size: 11.5px;
  color: var(--text-3);
}

.settings-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
}

.settings-head {
  flex: none;
  display: flex;
  align-items: center;
  justify-content: space-between;
  height: 60px;
  padding: 0 16px 0 24px;
  border-bottom: 1px solid var(--border);
}

.settings-head h2 {
  font-size: 17px;
  font-weight: 650;
}

.settings-body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 20px 24px 26px;
}

.pane {
  display: flex;
  flex-direction: column;
  gap: 14px;
  max-width: 720px;
}

.row-card {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 20px;
  padding: 14px 16px;
  border-radius: 14px;
  border: 1px solid var(--border);
  background: var(--bg-elevated);
}

.row-text strong {
  display: block;
  font-size: 14px;
  font-weight: 600;
}

.row-text p {
  margin-top: 3px;
  font-size: 12.5px;
  line-height: 1.65;
  color: var(--text-2);
}

.rounds-input {
  display: flex;
  align-items: center;
  gap: 6px;
  flex: none;
  font-size: 13px;
  color: var(--text-2);
}

.rounds-input .input {
  width: 78px;
  text-align: center;
}

.info-box {
  padding: 12px 14px;
  border-radius: 12px;
  background: var(--panel-2);
  border: 1px solid var(--border);
  font-size: 12.5px;
  line-height: 1.7;
  color: var(--text-2);
}

.info-box strong {
  display: block;
  margin-bottom: 2px;
  font-size: 13px;
  color: var(--text);
}

.info-box ul {
  padding-left: 18px;
  margin: 0;
}

.info-box kbd {
  font-family: var(--font-sans);
  font-size: 11.5px;
  border: 1px solid var(--border);
  border-radius: 5px;
  padding: 1px 5px;
  background: var(--panel);
  color: var(--text);
}

.theme-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 10px;
}

.theme-card {
  position: relative;
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 12px;
  border-radius: 14px;
  border: 1px solid var(--border);
  background: var(--bg-elevated);
  text-align: left;
  transition: border-color 0.16s var(--ease), background-color 0.16s var(--ease);
}

.theme-card:hover {
  border-color: var(--border-strong);
}

.theme-card.selected {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-soft);
}

.theme-swatch {
  display: flex;
  height: 62px;
  border-radius: 9px;
  overflow: hidden;
  border: 1px solid var(--border);
}

.theme-swatch .swatch-side {
  width: 30%;
}

.theme-swatch .swatch-main {
  flex: 1;
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: 6px;
  padding: 0 10px;
}

.theme-swatch .swatch-main i {
  display: block;
  height: 8px;
  border-radius: 4px;
}

.theme-swatch.system .swatch-side {
  background: linear-gradient(180deg, #131f2e 50%, #ecf1f5 50%);
}

.theme-swatch.system .swatch-main {
  background: linear-gradient(180deg, #101824 50%, #f5f7fa 50%);
}

.theme-swatch.system .swatch-main i {
  background: #42d9bd;
  opacity: 0.7;
}

.theme-swatch.dark .swatch-side {
  background: #131f2e;
}

.theme-swatch.dark .swatch-main {
  background: #101824;
}

.theme-swatch.dark .swatch-main i {
  background: #42d9bd;
  opacity: 0.75;
}

.theme-swatch.light .swatch-side {
  background: #ecf1f5;
}

.theme-swatch.light .swatch-main {
  background: #f5f7fa;
}

.theme-swatch.light .swatch-main i {
  background: #0b7a68;
  opacity: 0.75;
}

.theme-text {
  display: flex;
  flex-direction: column;
  gap: 2px;
  line-height: 1.45;
}

.theme-text strong {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 13.5px;
  font-weight: 600;
}

.theme-text em {
  font-style: normal;
  font-size: 11.5px;
  color: var(--text-3);
}

.theme-check {
  position: absolute;
  top: 10px;
  right: 10px;
  color: var(--accent);
}

.mode-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.mode-item {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 11px 13px;
  border-radius: 12px;
  border: 1px solid var(--border);
  background: var(--bg-elevated);
  text-align: left;
  transition: border-color 0.16s var(--ease), background-color 0.16s var(--ease);
}

.mode-item:hover {
  border-color: var(--border-strong);
}

.mode-item.selected {
  border-color: var(--accent);
  background: var(--accent-soft);
}

.radio-dot {
  width: 16px;
  height: 16px;
  margin-top: 3px;
  border-radius: 50%;
  border: 1.5px solid var(--border-strong);
  flex: none;
  position: relative;
}

.mode-item.selected .radio-dot {
  border-color: var(--accent);
}

.mode-item.selected .radio-dot::after {
  content: "";
  position: absolute;
  inset: 3px;
  border-radius: 50%;
  background: var(--accent);
}

.mode-text {
  display: flex;
  flex-direction: column;
  gap: 1px;
  line-height: 1.5;
}

.mode-text strong {
  font-size: 13.5px;
  font-weight: 600;
}

.mode-text em {
  font-style: normal;
  font-size: 12px;
  color: var(--text-3);
}

.proxy-fields {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 14px;
  border-radius: 12px;
  border: 1px solid var(--border);
  background: var(--bg-elevated);
}

.grid-2 {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  gap: 12px;
}

.mono {
  font-family: var(--font-mono);
}

.hint-line {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  font-size: 12.5px;
  line-height: 1.6;
  color: var(--text-3);
}

.hint-line.warn {
  color: var(--warn);
}

.pane-actions {
  display: flex;
  gap: 8px;
}

.stat-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px;
}

.stat {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 11px 13px;
  border-radius: 12px;
  border: 1px solid var(--border);
  background: var(--bg-elevated);
  min-width: 0;
}

.stat span {
  font-size: 12px;
  color: var(--text-3);
}

.stat strong {
  font-size: 13.5px;
  font-weight: 600;
  color: var(--text);
  overflow-wrap: anywhere;
}

.stat strong.path {
  font-family: var(--font-mono);
  font-size: 12px;
  font-weight: 500;
  color: var(--text-2);
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
}

.action-row {
  display: flex;
  gap: 8px;
  flex-wrap: wrap;
}

.danger-zone {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  padding: 14px 16px;
  border-radius: 14px;
  border: 1px solid color-mix(in srgb, var(--danger) 32%, transparent);
  background: var(--danger-soft);
}

.danger-text strong {
  font-size: 14px;
  color: var(--danger);
}

.danger-text p {
  margin: 3px 0 8px;
  font-size: 12.5px;
  line-height: 1.6;
  color: var(--text-2);
}

.check-line-label {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  font-size: 12.5px;
  color: var(--text-2);
  cursor: pointer;
}

.check-line-label input {
  margin-top: 3px;
  accent-color: var(--accent);
}

.about-head {
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 18px;
  border-radius: 16px;
  border: 1px solid var(--border);
  background: var(--bg-elevated);
}

.about-head h3 {
  font-size: 22px;
  font-weight: 700;
  line-height: 1.3;
}

.about-head p {
  font-size: 13px;
  color: var(--text-2);
  margin-bottom: 6px;
}

.about-head .badge {
  margin-right: 6px;
}

.update-card {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 14px 16px;
  border-radius: 14px;
  border: 1px solid var(--border);
  background: var(--bg-elevated);
}

.update-text strong {
  font-size: 14px;
}

.update-text p {
  margin-top: 3px;
  font-size: 12.5px;
  line-height: 1.6;
  color: var(--text-2);
}

.update-result {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 11px 14px;
  border-radius: 12px;
  border: 1px solid var(--border);
  background: var(--panel);
  font-size: 13px;
  color: var(--text-2);
}

.update-result.fresh {
  color: var(--accent);
  border-color: var(--accent-border);
  background: var(--accent-soft);
}

.update-result.error {
  color: var(--danger);
  border-color: color-mix(in srgb, var(--danger) 30%, transparent);
  background: var(--danger-soft);
}

.update-result strong {
  display: block;
  color: var(--text);
  font-size: 13.5px;
}

.update-result p {
  font-size: 12.5px;
  color: var(--text-2);
  margin-top: 2px;
}

@media (max-width: 860px) {
  .settings-overlay {
    padding: 12px;
  }

  .settings-panel {
    height: min(92vh, 760px);
  }

  .settings-nav {
    width: 64px;
    padding: 14px 6px;
  }

  .nav-title,
  .nav-foot,
  .nav-item span {
    display: none;
  }

  .nav-item {
    justify-content: center;
    padding: 0;
  }

  .settings-body {
    padding: 16px;
  }

  .theme-grid,
  .stat-grid,
  .grid-2 {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
