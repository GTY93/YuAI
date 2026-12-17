import { expect, it, vi } from 'vitest'
vi.mock('@/lib/bridge', () => ({ invoke: vi.fn(), openExternal: vi.fn() }))
import { invoke, openExternal } from '@/lib/bridge'
import { checkUpdate, setPreview, openRelease, updater } from '@/stores/updater'

it('只在点击时检查和打开发布页，切换渠道清除旧结果', async () => {
  expect(invoke).not.toHaveBeenCalled()
  setPreview(true)
  vi.mocked(invoke).mockResolvedValueOnce({ version: '1.0.0-alpha.3', notes: 'test' })
  await checkUpdate()
  expect(invoke).toHaveBeenCalledWith('find_release', { preview: true })
  expect(openExternal).not.toHaveBeenCalled()
  await openRelease()
  expect(openExternal).toHaveBeenCalledWith('https://github.com/GTY93/YuAI/releases/tag/v1.0.0-alpha.3')
  setPreview(false)
  expect(updater.offer).toBeNull()
  vi.mocked(invoke).mockResolvedValueOnce(null)
  await checkUpdate()
  expect(invoke).toHaveBeenLastCalledWith('find_release', { preview: false })
  expect(updater.message).toContain('暂无')
})
it('网络失败后可重试', async () => {
  vi.mocked(invoke).mockRejectedValueOnce('网络异常')
  await checkUpdate()
  expect(updater.error).toBe('网络异常')
  expect(updater.busy).toBe(false)
  vi.mocked(invoke).mockResolvedValueOnce(null)
  await checkUpdate()
  expect(updater.error).toBe('')
})
