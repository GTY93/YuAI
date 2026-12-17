import {expect,it} from 'vitest'
import {office} from '../src/lib/documents'
import {zipSync} from 'fflate'
const strToU8=(s:string)=>Uint8Array.from(new TextEncoder().encode(s))
it('提取 Word 多段正文',()=>{
 expect(office(zipSync({'word/document.xml':strToU8('<d xmlns:w="urn:word"><w:p><w:t>宇见</w:t></w:p><w:p><w:t>测试</w:t></w:p></d>')}),true)).toBe('宇见\n测试')
})
it('按坐标读取共享字符串和数值',()=>{
 const text=office(zipSync({'xl/sharedStrings.xml':strToU8('<sst><si><t>金额</t></si></sst>'),'xl/worksheets/sheet1.xml':strToU8('<d><row><c r="A1" t="s"><v>0</v></c><c r="C1"><v>25</v></c></row></d>')}),false)
 expect(text).toContain('A1=金额\tC1=25')
})
it('拒绝带文档类型定义的 XML',()=>{
 expect(()=>office(zipSync({'word/document.xml':strToU8('<!DOCTYPE d><d/>')}),true)).toThrow()
})
