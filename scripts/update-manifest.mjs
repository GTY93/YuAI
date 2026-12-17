import { readFileSync,writeFileSync,readdirSync,renameSync } from 'node:fs'
import { join } from 'node:path'
const dir=process.argv[2] || 'target/release/bundle/nsis'
const version=JSON.parse(readFileSync('package.json')).version
const exe=readdirSync(dir).filter(n=>n.endsWith('.exe'))
if(exe.length!==1 || process.env.INPUT_TAG!=='v'+version) throw Error('版本或安装包数量异常')
const signature=readFileSync(join(dir,exe[0]+'.sig'),'utf8').trim()
if(!signature || !Buffer.from(signature,'base64').toString().startsWith('untrusted comment:'))throw Error('缺少有效格式的更新签名')
const name='YuAI-x64-setup.exe'
for(const suffix of ['','.sig'])renameSync(join(dir,exe[0]+suffix),join(dir,name+suffix))
const url='https://github.com/GTY93/YuAI/releases/download/v'+version+'/'+name
writeFileSync(join(dir,'latest.json'),JSON.stringify({version,notes:readFileSync('RELEASE.md','utf8'),pub_date:new Date().toISOString(),platforms:{'windows-x86_64':{url,signature}}},null,2))
