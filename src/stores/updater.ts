import pkg from '../../package.json'
import { reactive } from 'vue'
import { invoke, openExternal } from '@/lib/bridge'

type Offer = { version: string; notes: string }
const saved = localStorage.getItem('update.preview')
export const updater = reactive({
  preview: saved === null ? pkg.version.includes('-') : saved === 'true',
  busy: false, message: '', error: '', offer: null as Offer | null,
})

export function setPreview(value: boolean) {
  if (updater.busy) return
  Object.assign(updater, { preview: value, offer: null, message: '', error: '' })
  localStorage.setItem('update.preview', String(value))
}

export async function checkUpdate() {
  if (updater.busy) return
  Object.assign(updater, { busy: true, error: '', message: '', offer: null })
  try {
    updater.offer = await invoke<Offer | null>('find_release', { preview: updater.preview })
    if (!updater.offer) updater.message = '当前渠道暂无更高版本'
  } catch (e) {
    updater.error = typeof e === 'string' ? e : '检查更新失败，请稍后重试'
  } finally {
    updater.busy = false
  }
}

export async function openRelease() {
  if (!updater.offer) return
  const url = 'https://github.com/GTY93/YuAI/releases/tag/v' + encodeURIComponent(updater.offer.version)
  try {
    await openExternal(url)
  } catch {
    updater.error = '请在浏览器中打开 ' + url
  }
}
