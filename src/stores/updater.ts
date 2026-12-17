import pkg from '../../package.json'
import { reactive } from 'vue'
import { Channel } from '@tauri-apps/api/core'
import { invoke, isTauri } from '@/lib/bridge'
import { askConfirm, state, toast } from './app'

type Offer = { version:string; notes:string; signed_client:boolean }
const pref = (key:string) => localStorage.getItem('update.'+key)
export const updater = reactive({
  preview: pref('preview') === null ? pkg.version.includes('-') : pref('preview') === 'true',
  auto: pref('auto') !== 'false', busy:false, message:'', error:'',
  offer:null as Offer|null
})
const u=updater
export function preference(key:'preview'|'auto',value:boolean){
  u[key]=value
  localStorage.setItem('update.'+key,String(value))
  if(key==='preview'){u.offer=null;u.message='';u.error=''}
}
export async function checkUpdate(silent=false){
  if(u.busy || (silent && (!u.auto || !isTauri)))return
  u.busy=true;u.error='';u.message='';u.offer=null
  try{
    const offer=await invoke<Offer|null>('find_release',{preview:u.preview})
    if(!offer){u.message='当前渠道暂无更高版本';return}
    if(silent && pref('skip')===offer.version)return
    u.offer=offer
    if(silent)toast('info','发现 YuAI '+offer.version,'请前往设置 → 关于查看更新')
  }catch(e){u.error=typeof e==='string'?e:'检查更新失败，请稍后重试'}
  finally{u.busy=false}
}
export function skipUpdate(){
  if(u.offer)localStorage.setItem('update.skip',u.offer.version)
  u.offer=null;u.message='已跳过。手动检查仍可查看此版本。'
}
export async function installUpdate(){
  const offer=u.offer
  if(!offer?.signed_client || u.busy || state.generating)return
  const choice=await askConfirm({title:'安装 YuAI '+offer.version+'？',body:'请先保存未发送的内容。验证签名通过后将关闭应用并安装，完成后重新启动。',buttons:[{label:'下载并安装',value:'ok',kind:'primary'},{label:'取消',value:'cancel',kind:'ghost'}]})
  if(choice!=='ok'||u.busy||u.offer!==offer||state.generating)return
  u.busy=true;u.error='';u.message='正在获取更新清单…'
  try{
    const progress=new Channel<[number,number|null]>()
    progress.onmessage=([done,total])=>{
      u.message=total && done>=total?'下载完成，正在验证签名…':'下载中 '+(total?Math.floor(done*100/total)+'%':(done/1048576).toFixed(1)+' MB')
    }
    await invoke('install_release',{version:offer.version,progress})
    u.message='已启动安装程序'
  }catch(e){u.message='';u.error=typeof e==='string'?e:'更新失败，请重试'}
  finally{u.busy=false}
}
