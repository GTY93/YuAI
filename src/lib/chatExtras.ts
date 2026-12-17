export function modelList(models:string[], current:string, favorites:string[], filter:string) {
  return [...new Set([current,...models].filter(Boolean))]
    .filter(m=>m.toLowerCase().includes(filter.trim().toLowerCase()))
    .sort((a,b)=>Number(favorites.includes(b))-Number(favorites.includes(a)))
}
export function textAttachment(name:string, data:string) {
  if (!/\.(txt|md|csv|json|log|ts|js|py|rs|html|css|yaml|yml|xml|sql|toml)$/i.test(name) || data.includes('\0'))
    throw Error('仅支持 UTF-8 文本、Markdown、CSV、JSON 和常用代码文件')
  if (!data.trim() || data.length>100000) throw Error('文件为空或超过 10 万字符')
  return '【附件 '+name+'】\n'+data+'\n【附件结束】'
}
