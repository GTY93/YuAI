import { expect, it } from 'vitest'
import { modelList, textAttachment } from '@/lib/chatExtras'
it('模型去重、搜索与常用优先',()=>{
  expect(modelList(['A','B','B'],'A',['B'],'')).toEqual(['B','A'])
  expect(modelList(['abc'],'Z',[],'AB')).toEqual(['abc'])
})
it('保留文本内容并拒绝二进制和超限文件',()=>{
  expect(textAttachment('a.md','## 你好')).toContain('## 你好')
  for(const value of ['','a\0b','a'.repeat(100001)])expect(()=>textAttachment('x.txt',value)).toThrow()
  expect(()=>textAttachment('x.exe','a')).toThrow()
})
