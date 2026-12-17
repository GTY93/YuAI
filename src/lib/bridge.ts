import { invoke as tauriInvoke } from '@tauri-apps/api/core'
import { listen as tauriListen } from '@tauri-apps/api/event'
import { open as openDialog, save as saveDialog } from '@tauri-apps/plugin-dialog'
import { openUrl } from '@tauri-apps/plugin-opener'
import type { ChatEvent } from './types'

/** 是否运行在 Tauri 桌面容器中 */
export const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
const devMock = import.meta.env.DEV

type MockModule = typeof import('./mock')
let mockPromise: Promise<MockModule> | null = null

function loadMock(): Promise<MockModule> {
  if (!mockPromise) mockPromise = import('./mock')
  return mockPromise
}

/**
 * 统一命令入口：桌面端调用 Rust 命令；仅在 `vite dev` 浏览器预览时使用内存模拟数据。
 * 生产构建不包含模拟实现。
 */
export async function invoke<T>(command: string, args: Record<string, unknown> = {}): Promise<T> {
  if (isTauri) {
    return tauriInvoke<T>(command, args)
  }
  if (devMock) {
    const mock = await loadMock()
    return mock.mockInvoke(command, args) as Promise<T>
  }
  throw new Error('YuAI 需要在 Windows 桌面客户端中运行。')
}

export async function listenChat(handler: (event: ChatEvent) => void): Promise<() => void> {
  if (isTauri) {
    return tauriListen<ChatEvent>('yuai://chat', (event) => handler(event.payload))
  }
  if (devMock) {
    const mock = await loadMock()
    return mock.mockListen(handler)
  }
  return () => undefined
}

interface FileFilter {
  name: string
  extensions: string[]
}

export async function pickSavePath(defaultName: string, filters?: FileFilter[]): Promise<string | null> {
  if (isTauri) {
    const result = await saveDialog({ defaultPath: defaultName, filters })
    return typeof result === 'string' ? result : null
  }
  if (devMock) return `/mock/${defaultName}`
  return null
}

export async function pickOpenPath(filters?: FileFilter[]): Promise<string | null> {
  if (isTauri) {
    const result = await openDialog({ multiple: false, directory: false, filters })
    return typeof result === 'string' ? result : null
  }
  if (devMock) return '/mock/backup.sqlite'
  return null
}

export async function openExternal(url: string): Promise<void> {
  if (isTauri) {
    await openUrl(url)
    return
  }
  if (devMock) {
    window.open(url, '_blank', 'noopener,noreferrer')
  }
}
