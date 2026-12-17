import {unzipSync} from 'fflate'
import {textAttachment} from './chatExtras'
import worker from 'pdfjs-dist/legacy/build/pdf.worker.min.mjs?url'

function checked(s:string){
 if(s.length>100000)throw Error('提取内容超过 10 万字符，请拆分文件')
 return s
}
function nodes(el:Document|Element,name:string){
 return Array.from(el.getElementsByTagNameNS('*',name))
}
export function office(bytes:Uint8Array,word:boolean){
 let total=0
 const parts=unzipSync(bytes,{filter:f=>{
   const take=word?f.name==='word/document.xml':/^xl\/(sharedStrings|worksheets\/sheet\d+)\.xml$/.test(f.name)
   if(take && (total+=f.originalSize)>12000000)throw Error('解压内容过大')
   return take
 }})
 function read(name:string){
   if(!parts[name])throw Error('缺少文档正文')
   const xml=new TextDecoder('utf-8',{fatal:true}).decode(parts[name])
   if(/<!DOCTYPE/i.test(xml))throw Error('不支持此文档结构')
   const doc=new DOMParser().parseFromString(xml,'application/xml')
   if(nodes(doc,'parsererror').length)throw Error('文件结构异常')
   return doc
 }
 const value=(el:Element)=>nodes(el,'t').map(t=>t.textContent).join('')
 if(word)return checked(nodes(read('word/document.xml'),'p').map(value).join('\n'))
 const shared='xl/sharedStrings.xml'
 const strings=parts[shared]?nodes(read(shared),'si').map(value):[]
 let result=''
 for(const name of Object.keys(parts).filter(x=>x!==shared).sort((a,b)=>a.localeCompare(b,'en',{numeric:true}))){
   let sheet=''
   for(const row of nodes(read(name),'row')){
     for(const cell of nodes(row,'c')){
       const type=cell.getAttribute('t')
       const v=nodes(cell,'v')[0]?.textContent??''
       const data=type==='s'?strings[Number(v)]:type==='inlineStr'?value(cell):v
       if(data)sheet=checked(sheet+(cell.getAttribute('r')||'')+'='+data+'\t')
     }
     sheet=checked(sheet+'\n')
   }
   if(sheet.trim())result=checked(result+name.slice(14,-4)+'\n'+sheet)
 }
 return result
}
async function pdf(bytes:Uint8Array){
 const lib=await import('pdfjs-dist/legacy/build/pdf.mjs')
 lib.GlobalWorkerOptions.workerSrc=worker
 const task=lib.getDocument({data:bytes,isEvalSupported:false,disableFontFace:true})
 try{
   const doc=await task.promise
   if(doc.numPages>100)throw Error('PDF 最多 100 页')
   let result=''
   for(let i=1;i<=doc.numPages;i++){
     const page=await doc.getPage(i)
     const text=await page.getTextContent()
     for(const item of text.items)if('str' in item)result=checked(result+item.str+(item.hasEOL?'\n':' '))
     result+='\n'
     page.cleanup()
   }
   return checked(result)
 }finally{await task.destroy()}
}
export async function extract(file:File){
 const doc=/\.(pdf|docx|xlsx)$/i.test(file.name)
 if(file.size>(doc?10485760:400000))throw Error('文档限 10 MiB，文本限 400 KB')
 const bytes=new Uint8Array(await file.arrayBuffer())
 if(!doc)return textAttachment(file.name,new TextDecoder('utf-8',{fatal:true}).decode(bytes))
 const body=/\.pdf$/i.test(file.name)?await pdf(bytes):office(bytes,/\.docx$/i.test(file.name))
 if(!body.trim())throw Error('没有可提取的文字，扫描件请先做 OCR')
 return '【附件 '+file.name+'】\n'+body.trim()+'\n【附件结束】'
}
