import { expect, it, vi } from 'vitest'
vi.mock('@/lib/bridge',()=>({isTauri:true,invoke:vi.fn()}))
vi.mock('@/stores/app',()=>({toast:vi.fn(),askConfirm:vi.fn(),state:{}}))
import { invoke } from '@/lib/bridge'
import { checkUpdate,preference,skipUpdate,updater } from '@/stores/updater'
it('关闭启动检查、跳过版本和手动检查相互独立',async()=>{
  const release={version:'1.0.0-alpha.3',notes:'test',signed_client:true}
  vi.mocked(invoke).mockResolvedValue(release)
  preference('auto',false)
  await checkUpdate(true)
  expect(invoke).not.toHaveBeenCalled()
  preference('auto',true)
  await checkUpdate(true)
  expect(updater.offer).toEqual(release)
  skipUpdate()
  await checkUpdate(true)
  expect(updater.offer).toBeNull()
  await checkUpdate()
  expect(updater.offer).toEqual(release)
  preference('preview',false)
  expect(updater.offer).toBeNull()
  vi.mocked(invoke).mockResolvedValue(null)
  await checkUpdate()
  expect(invoke).toHaveBeenLastCalledWith('find_release',{preview:false})
  expect(updater.error).toBe('')
})
