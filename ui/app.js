"use strict";
const $=id=>document.getElementById(id);
const esc=s=>String(s??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const paths={
 home:'M3 10 12 3l9 7v10h-6v-7H9v7H3z',
 palette:'M12 3a9 9 0 1 0 0 18c2.8 0 2.4-1.8 2.1-2.8-.4-1.9.5-3 2.5-3 3.2 0 4.6-1.8 4.4-4.2C20.7 6.7 17 3 12 3zM7 12h.6m1.2-3.8h.6m3.3-1h.6m2.8 2.5h.6',
 tools:'M14 5a5.5 5.5 0 0 0-1.2 5.9L4 18a2 2 0 0 0 3 3l7.3-8.5A5.5 5.5 0 0 0 21 6l-4 3-2-2 2-4Z',
 remote:'M3 16V5h18v11h-4M3 16h7m-4 4h4m3-9 7 4-3 1 2 4-2 1-2-4-2 2z',
 relay:'M8 8l-2 8m12 0-4-8M9 18h6M15 5a3 3 0 1 1-6 0 3 3 0 1 1 6 0M8 18a3 3 0 1 1-6 0 3 3 0 1 1 6 0m14 0a3 3 0 1 1-6 0 3 3 0 1 1 6 0',
 clip:'M8 5H5a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-3M8 3h8v4H8zM8 12h8m-8 4h5',
 copy:'M9 9h12v12H9zM15 6V3H3v12h3',
 edge:'M11 4H4a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h7m5-16h3a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2h-3M7 12h10m-4-4 4 4-4 4',
 phone:'M7 2h10a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2Zm3 16.5h4',
 guide:'M12 6c-2-2-6-3-10-2v15c4-1 8 0 10 2 2-2 6-3 10-2V4c-4-1-8 0-10 2Zm0 0v15',
 mini:'M20 8V5a2 2 0 0 0-2-2H4a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h3M11 11h11v10H11z',
 restore:'M14 4h6v6m0-6-7 7m-3 9H4v-6m0 6 7-7',
 back:'M20 12H4m7-7-7 7 7 7',
 files:'M3 7h17l-4-4m5 14H4l4 4M3 7v4m18 6v-4',
 keys:'M4 5h16q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V7q0-2 2-2ZM6 9h.1m3.9 0h.1m3.9 0h.1m3.9 0h.1M6 12h.1m3.9 0h.1m3.9 0h.1m3.9 0h.1M8 15.5h8',
 history:'M3 5v5h5M3.5 10a9 9 0 1 1 .5 6M12 7v5l3 2',
 settings:'M9.5 3 10 1.8h4L15 4l2 1.2 2.5-.2 2 3.5-1.5 2v3l1.5 2-2 3.5-2.5-.2L15 20l-1 2.2h-4L9 20l-2-1.2-2.5.2-2-3.5 1.5-2v-3l-1.5-2 2-3.5 2.5.2L9 4Zm6 9a3.5 3.5 0 1 1-7 0 3.5 3.5 0 1 1 7 0',
 folder:'M3 9V5q0-1 1-1h5l2 2h8q1 0 1 1v2M4 9h17l-2 10H3L2 9Z',
 pc:'M4 4h16q2 0 2 2v9q0 2-2 2H4q-2 0-2-2V6q0-2 2-2Zm8 13v4m-5 0h10',
 arrow:'m9 6 6 6-6 6', plus:'M12 5v14M5 12h14', close:'m6 6 12 12M6 18 18 6',
 send:'m21 3-7 18-4-7-7-4ZM10 14 21 3',recv:'M12 3v11m-4-4 4 4 4-4M4 14v4q0 2 2 2h12q2 0 2-2v-4',
 file:'M6 3h8l5 5v13H5V3h1Zm8 0v6h5M9 13h6m-6 4h4',
 lock:'M5 10h14v11H5Zm3 0V7a4 4 0 0 1 8 0v3m-4 5v2',
 link:'M10 14a5 5 0 0 0 7 0l3-3a5 5 0 0 0-7-7l-2 2m3 4a5 5 0 0 0-7 0l-3 3a5 5 0 0 0 7 7l2-2',
 check:'m4 12 5 5L20 6',down:'m6 9 6 6 6-6',stop:'M6 6h12v12H6z',edit:'M3 21h4L21 7l-4-4L3 17ZM14 6l4 4',wifi:'M2 9a15 15 0 0 1 20 0M5 13a11 11 0 0 1 14 0m-11 4a6.5 6.5 0 0 1 8 0m-4 3h.01'
};
paths.book='M5 3h12a2 2 0 0 1 2 2v16H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zm2 0v18m3-13h6m-6 4h6';
paths.chat='M4 5h16q1 0 1 1v10q0 1-1 1H9l-5 4v-4H4q-1 0-1-1V6q0-1 1-1Z';
const i=n=>n?`<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><path d="${paths[n]}"/></svg>`:'';
const btn=(op,label,ic='',cls='white',id=0,disabled=false)=>`<button data-op="${op}" data-id="${esc(id)}" class="${cls}" ${disabled?'disabled':''} title="${esc(label||'关闭')}" aria-label="${esc(label||'关闭')}">${i(ic)}${esc(label)}</button>`;
const text=(s,cls='')=>`<span class="ell ${cls}" title="${esc(s)}">${esc(s)}</span>`;
const sizes=n=>{let j=0;while(n>=1024&&j<5){j++;n/=1024}return (j&&n<100?n.toFixed(1):Math.round(n))+' '+['B','KB','MB','GB','TB','PB'][j]};
const put=(id,html)=>{let el=$(id);if(el.last!==html){let pos=el.querySelector('.list')?.scrollTop;el.innerHTML=html;el.last=html;if(pos&&el.querySelector('.list'))el.querySelector('.list').scrollTop=pos}};
const sum=items=>sizes(items.reduce((n,f)=>n+f.size,0));
paths.connectPage=paths.link;
const titles={connectPage:'连接',files:'文件互传',keys:'鼠标跨屏',remote:'远程桌面',book:'设备簿',history:'传输记录',settings:'设置',guide:'使用教程'};
let m,tab='connectPage',panel='',side='right',lastNote=0,timer,dialogKey='',beforeGuide='files';
let networkTarget=null,lastDirect=null,addressDraft='';
const navigation=['connectPage','keys','files','remote','book','history'];
let bookDraft,bookPreset,bookSearch='',bookGroup='';
let chatDraft='',directDraft='',lastSid=-1,lastChatSig='';
const chatBad=/[\u0000-\u001f\u007f-\u009f\u2028-\u202e\u2066-\u2069]/;
const unicodeBad=/[\u0000-\u001f\u007f-\u009f\u2028\u2029]/;
const utf8Len=s=>new TextEncoder().encode(s).length;
const qualities=[['saver','省流'],['balanced','均衡'],['sharp','清晰']];
const resolutions=[['auto','自动'],['480','480p'],['720','720p'],['1080','1080p']];
function frameRateValue(input,caps){
 const value=input.trim();
 if(!value)return 'auto';
 if(!/^[1-9][0-9]{0,2}$/.test(value)||Number(value)>120)return null;
 if(caps.custom_frame_rate||['5','10','15'].includes(value)
   ||caps.extended_frame_rate&&['24','30','45','60'].includes(value))return value;
 return null;
}
function videoBitrateValue(input){
 const value=input.trim();
 if(!value)return 'auto';
 return /^[1-9][0-9]{3,4}$/.test(value)&&Number(value)>=1000&&Number(value)<=50000?value:null;
}
const snapshotMode=()=>m?.sharing?.side==='view'&&m.link.extra?.caps?.picture_mode&&m.link.extra.view?.picture_mode!=='stream';
const remoteShortcuts=[
 ['copy','Ctrl+C',[[162,false],[67,false]]],
 ['paste','Ctrl+V',[[162,false],[86,false]]],
 ['undo','Ctrl+Z',[[162,false],[90,false]]],
 ['all','Ctrl+A',[[162,false],[65,false]]],
 ['switch','Alt+Tab',[[164,false],[9,false]]],
 ['refresh','F5',[[116,false]]]
];

const themes={auto:'跟随系统',mint:'薄荷海湾',reef:'晴空蓝',iris:'紫藤花园',apricot:'杏桃日落',night:'午夜星河',pine:'深林萤火',ink:'墨黑金'};
const sections={general:['pc','通用'],look:['palette','外观'],network:['wifi','网络与诊断'],privacy:['lock','安全与权限'],account:['link','账号']};
const darkQuery=window.matchMedia?.('(prefers-color-scheme: dark)');
const reduceQuery=window.matchMedia?.('(prefers-reduced-motion: reduce)');
const preference=(key,fallback)=>{try{return localStorage.getItem('linkloom.'+key)||fallback}catch{return fallback}};
function savePreference(key,value){
 try{localStorage.setItem('linkloom.'+key,value)}catch{toast('当前仅在本次运行中生效')}
}
let theme=preference('theme','auto'),motion=preference('motion','yes')!=='no',section='general';
let dialPassword=preference('dialPassword','');
if(dialPassword.trim().toLowerCase()==='admin')dialPassword='';
if(!Object.hasOwn(themes,theme))theme='auto';
const systemSkin=()=>darkQuery?.matches?'night':'mint';
const animated=()=>motion;
const finiteMotion=new Map();
function cancelMotion(){
 for(const animation of finiteMotion.values())animation.cancel();
 finiteMotion.clear()
}
function animateOnce(el,frames,options){
 if(!el?.animate||!animated()||document.hidden)return;
 finiteMotion.get(el)?.cancel();
 const animation=el.animate(frames,options);
 finiteMotion.set(el,animation);
 animation.onfinish=animation.oncancel=()=>{if(finiteMotion.get(el)===animation)finiteMotion.delete(el)}
}
function applyLook(){
 const root=document.documentElement;
 root.dataset.skin=theme==='auto'?systemSkin():theme;
 root.dataset.motion=animated()?'yes':'no';
 if(!animated())cancelMotion()
}
applyLook();
for(const q of [darkQuery,reduceQuery])q?.addEventListener('change',()=>{
 applyLook();if(m&&tab==='settings'&&section==='look')render()
});
// Stagger a small number of composited layers. Never animate a live surface
// or capture the old page (it may contain pairing codes or screen content).
function enterPage(direction=0){
 if(!animated()||m.mini||live(m.sharing))return;
 const easing='cubic-bezier(.2,.76,.25,1)';
 animateOnce($('header').querySelector('h1'),[
  {opacity:.65,translate:'0 '+direction*9+'px'},{opacity:1,translate:'0 0'}
 ],{duration:160,easing});
 const elements=document.querySelectorAll('#hero .hero,#hero .quick>.row,#page .grid>.card,#page>.rows>.sheet,#page>.rows>.hero,#page>.sheet,#page .lesson,#page>.preferences>.sheet');
 for(const [n,el] of Array.from(elements).slice(0,4).entries()){
  animateOnce(el,[
   {opacity:.66,translate:'0 '+(direction||1)*13+'px'},
   {opacity:1,translate:'0 0'}
  ],{duration:218,delay:n*16,easing,fill:'backwards'})
 }
}
const spaced=s=>String(s||'').replace(/^(\d{3})(\d{3})(\d{3})$/,'$1 $2 $3');
function copyText(id){
 const el=$(id);if(!el)return;
 const select=()=>{
   const r=document.createRange();r.selectNodeContents(el);
   const s=window.getSelection();s.removeAllRanges();s.addRange(r);
   toast('已选中，请按 Ctrl+C 复制')
 };
 const value=el.textContent.replace(/\s/g,'');
 if(!/^\d{8,9}$/.test(value))return;
 if(!navigator.clipboard?.writeText||m.clip?.enabled)return select();
 navigator.clipboard.writeText(value).then(()=>toast('已复制到剪贴板'),select)
}
function copyValue(val){
 if(!val)return;
 const fallback=()=>{
  const ta=document.createElement('textarea');ta.value=val;ta.style.position='fixed';ta.style.opacity='0';
  document.body.appendChild(ta);ta.select();
  try{document.execCommand('copy');toast('已复制 '+val)}catch{toast(val)}
  ta.remove()
 };
 if(!navigator.clipboard?.writeText)return fallback();
 navigator.clipboard.writeText(val).then(()=>toast('已复制 '+val),fallback)
}
const ready=()=>m.link.phase==='ready';
const lastReceived=()=>m.history.find(x=>!x.sent&&x.result==='完成');
function toast(s){
 const el=$('toast');
 el.textContent=s;
 animateOnce(el,[{opacity:0,translate:'0 9px',scale:.97},{opacity:1,translate:'0 0',scale:1}],{duration:245,easing:'cubic-bezier(.18,.84,.24,1)'});
 clearTimeout(timer);timer=setTimeout(()=>el.textContent='',3600)
}
function send(op,data={}){window.ipc.postMessage(JSON.stringify({op,sid:m.sid,...data}))}
function go(next){
 if(next!=='remote'&&remotePending(m?.sharing))leaveView();
 if(next==='guide'&&tab!=='guide')beforeGuide=tab;
 const changed=tab!==next;
 const from=navigation.indexOf(tab),to=navigation.indexOf(next);
 if(changed)cancelMotion();
 tab=next;panel='';window.scrollTo(0,0);render();if(changed)enterPage(from<0||to<0?0:Math.sign(to-from))
}
function drag(on){document.body.classList.toggle('dragFile',on);$('drop').classList.toggle('show',on&&!document.querySelector('[data-send-drop=true]'))}
function applyMeter(job,meter){
 if(!job||!meter||meter[0]!==job.id||meter[1]===job.done)return false;
 job.done=meter[1];return true
}
window.syncProgress=(sid,meters)=>{
 if(m?.sid!==sid)return;
 const outgoing=applyMeter(m.outgoing,meters[0]),incoming=applyMeter(m.incoming,meters[1]);
 if(!outgoing&&!incoming)return;
 if(m.mini){put('widget',widget());return}
 if(tab!=='files')return;
 if(outgoing)paintProgress('sendMeter',m.outgoing);
 if(incoming)paintProgress('receiveMeter',m.incoming)
};
window.sync=(data,meters)=>{
  if(meters){applyMeter(data.outgoing,meters[0]);applyMeter(data.incoming,meters[1])}
  if(!m && Object.hasOwn(opposite,data.config.side))side=data.config.side;
  if(m && !m.link.phase && data.link.phase)panel='';
  if(m && panel==='clipboard' && (m.sid!==data.sid||data.link.phase!=='ready'||data.clip?.local))panel='';
  const resized=!!m?.mini!==!!data.mini;
  if(remotePending(m?.sharing)&&data.mini&&!m.mini)leaveView();
  if(!remotePending(data.sharing)||data.sid!==m?.sid||data.sharing?.id!==m?.sharing?.id)leaving=false;
  if(data.sid!==lastSid){chatDraft='';directDraft='';lastSid=data.sid;lastChatSig=''}
  if(data.link.phase!=='ready'){chatDraft='';directDraft=''}
  if(live(data.sharing)&&!live(m?.sharing)&&!data.mini&&!leaving){tab='remote';panel='';window.scrollTo(0,0)}
  if(screenSwap&&(data.sid!==screenSwap.sid||data.sharing?.id!==screenSwap.id||!live(data.sharing)))finishScreenSwap();
  if(live(m?.sharing)&&(!live(data.sharing)||data.mini||data.sid!==m.sid||data.sharing?.id!==m.sharing?.id)){resetView();put('page','')}
  const first=!m,connected=m?.link.phase!=='ready'&&data.link.phase==='ready';
  const found=!!m&&!m.link.phase&&!data.link.phase&&data.peers.some(p=>!m.peers.some(prev=>prev.ip===p.ip));
  m=data;
  if(resized){
    cancelMotion();
    document.body.classList.toggle('compact',!!m.mini);
    panel='';dialogKey='';put('modal','');drag(false);
    document.querySelector('main').inert=false;document.querySelector('aside').inert=false;
    $('toast').textContent='';
    if(!m.mini&&(m.incoming?.phase==='wait'||m.link.extra?.pick))tab='files'
  }
  if(m.note[0]!==lastNote){lastNote=m.note[0];if(!m.mini)toast(m.note[1])}
  render();
  if(first||resized)enterPage();
  else if((found||connected)&&tab==='files'&&!m.mini){
   animateOnce(document.querySelector('.hub .intro'),[{opacity:.45,translate:'-8px 0'},{opacity:1,translate:'0 0'}],{duration:320,easing:'ease-out'})
   animateOnce(document.querySelector('.hub .tag .dot'),[{scale:.7},{scale:1.9,offset:.42},{scale:1}],{duration:400,easing:'ease-out'})
  }
};
const art=$('picture').innerHTML;
const fileArt=`<svg viewBox="0 0 100 78" fill="none"><ellipse cx="51" cy="69" rx="35" ry="5" fill="#d9eee7"/><path d="M18 61V22q0-6 6-6h17l8 8h29q5 0 5 6v31z" fill="#17a386"/><rect x="36" y="11" width="35" height="39" rx="4" fill="#ffcf6b" transform="rotate(15 53 30)"/><g transform="rotate(-8 47 30)"><rect x="27" y="9" width="36" height="39" rx="4" fill="white" stroke="#a4cdc1"/><path d="M34 17h19m-19 6h23m-23 6h14" stroke="#a8d4c8" stroke-width="2.6" stroke-linecap="round"/></g><path d="M16 36q-1-5 4-5h63q5 0 4 5l-5 25q-1 5-7 5H27q-6 0-7-5z" fill="#53c6ad"/><path stroke="white" stroke-width="3" stroke-linecap="round" d="M51 55V41m-6 6 6-6 6 6"/><path stroke="#e8aa38" stroke-width="2.5" stroke-linecap="round" d="M13 15H6m3.5-3.5v7"/></svg>`;
const boxArt=`<svg viewBox="0 0 100 78" fill="none"><ellipse cx="50" cy="67" rx="34" ry="4" fill="#e6edf4"/><path d="M16 46 30 23h40l14 23-4 12H20z" fill="#d8e5f1" stroke="#bacfe1" stroke-width="1.5"/><path d="M25 44 34 30h32l9 14-8 10H32z" fill="#a6bfd6"/><rect x="32" y="17" width="37" height="31" rx="4" fill="#f6faff" stroke="#c8dbe9" stroke-width="1.6" transform="rotate(9 50 34)"/><path d="M42 25l17 3m-18 4 11 2" stroke="#c1d8e9" stroke-width="2.7" stroke-linecap="round"/><path d="M16 44h22q3 10 12 10t12-10h22v16q0 6-6 6H22q-6 0-6-6z" fill="#e5eff8" stroke="#b5cde2" stroke-width="1.6"/><path d="M21 16 17 12m62 3 4-4M51 9V4" stroke="#a9c3db" stroke-width="2.4" stroke-linecap="round"/></svg>`;
const clearWarning='文件未加密';
function nicChips(){
 const list=m.nics||[];
 if(!list.length)return '<div class="nicBar"><small class="muted">暂无可用 IPv4</small></div>';
 return `<div class="nicBar">${list.map(n=>`<button class="nicChip" data-op="copyAddr" data-id="${esc(n.ip)}" title="点击复制 ${esc(n.ip)}"><span>${esc(n.route)}</span><b>${esc(n.ip)}</b>${i('copy')}</button>`).join('')}</div>`
}
const items=(arr,editable=false,disabled=false)=>`<div class="list">${arr.map((f,k)=>`<div class="row item"><span class="square">${i('file')}</span><div class="grow"><b>${text(f.name)}</b><small>${sizes(f.size)}</small></div>${editable?btn('remove','','close','icon',k,disabled):''}</div>`).join('')}</div>`;
function progress(j,id,label){
 return `<div class="task" id="${id}"><div class="space"><b data-pct></b><small data-rate></small></div><div class="progress" role="progressbar" aria-label="${label}" aria-valuenow="0"><div></div></div><div class="space"><small data-bytes></small>${btn('cancel','取消','','text',j.id)}</div></div>`
}
function paintProgress(id,j){
 const task=$(id);
 if(!task||!j)return;
 const done=j.done||0,ratio=j.total?Math.min(1,done/j.total):0,percent=Math.floor(ratio*100);
 const [pct,rate,bar,bytes]=task.parts??=Array.from(task.querySelectorAll('[data-pct],[data-rate],.progress,[data-bytes]'));
 if(task.ratio!==ratio){
   task.ratio=ratio;bar.style.setProperty('--fill',ratio);
   bar.setAttribute('aria-valuenow',percent);pct.textContent=percent+'%'
 }
 const speed=sizes(done/Math.max(.25,(Date.now()-j.start)/1000))+'/s';
 const amount=sizes(done)+' / '+sizes(j.total);
 if(rate.textContent!==speed)rate.textContent=speed;
 if(bytes.textContent!==amount)bytes.textContent=amount
}
function rowTitle(label,ic,action=''){return `<div class="head"><h3>${i(ic)}${label}</h3>${action}</div>`}
function clipLabel(){
 const c=m.clip||{};
 if(!ready())return '连接后开启';
 if(c.enabled)return m.link.mobile?'文字同步中':'自动同步中';
 if(c.local)return '等待对方';
 if(c.remote)return '对方已开启';
 return '未开启'
}
function clipToggle(){
 const on=ready()&&!!m.clip?.local;
 const hint=on?'关闭本次剪贴板共享':ready()?'授权共享剪贴板':'请先连接设备';
 return `<button data-op="toggleClip" class="toggle" role="switch" aria-checked="${on}" title="${hint}" aria-label="${hint}" ${!ready()?'disabled':''}><span></span></button>`
}
const positions={
 'top-left':['左上角','↖'],'top':['上方','↑'],'top-right':['右上角','↗'],
 'left':['左侧','←'],center:['本机',''],'right':['右侧','→'],
 'bottom-left':['左下角','↙'],'bottom':['下方','↓'],'bottom-right':['右下角','↘']
};
const opposite={'top-left':'bottom-right','top-right':'bottom-left',top:'bottom',left:'right',right:'left','bottom-left':'top-right','bottom-right':'top-left',bottom:'top'};
function sideOf(s){
 const v=s?.side?.replace(/^edge-/,'');
 return Object.hasOwn(opposite,v)?v:side
}
function gate(v){return positions[v][0]+(v.includes('-')?'':'边缘')}
function shareTitle(s){
 if(s.side==='phone')return s.phase==='asking'?'等待手机确认投屏':s.touch?'正在操作手机':'正在查看手机';
 if(s.side==='view')return ({asking:'等待对方允许远程桌面',offer:'收到远程控制请求',receiving:'单屏画面和键鼠共享中',sending:'正在远程控制'})[s.phase]||'远程桌面';
 const mobile=s.side==='mobile';
 return ({
   asking:'等待对方同意共享', offer:mobile?'手机请求控制本机':'收到键鼠共享请求',
   armed:'等待跨屏 · 移到'+gate(sideOf(s)),
   sending:'正在控制对方电脑', receiving:mobile?'手机正在控制本机':'对方正在控制本机'
 })[s.phase]||'键鼠共享中'
}
function filePage(){
 const out=m.outgoing,q=out?.items||m.queue,r=m.incoming,has=!!q.length,last=lastReceived();
 const left=m.packing?`<div class="empty">${fileArt}<b>打包中…</b>${btn('unpack','取消打包','','text')}</div>`:has?items(q,!out):`<div class="dropzone" data-op="pick">${fileArt}<b>拖放文件到这里</b><div class="buttons">${btn('pick','选择文件','','text',0)}<small>或</small>${btn('folder','添加文件夹','','text',0)}</div></div>`;
 const actions=out?out.phase==='wait'?btn('cancel','等待接收 · 取消','','white foot',out.id):progress(out,'sendMeter','发送进度'):btn(has&&!ready()?'connect':'send',has?(ready()?'发送 '+q.length+' 项 · '+sum(q):'连接后发送'):'发送文件','send','primary foot',0,!has||m.packing||false||(!ready()&&!!m.link.phase));
 const receive=r?items(r.items)+(r.phase==='active'?progress(r,'receiveMeter','接收进度'):''):last?`<div class="row received"><span class="badge">${i('check')} 已接收</span>${text(last.peer,'fine muted')}</div>`+items(last.items)+btn('copyLast','复制文件','copy','white foot'):`<div class="empty">${boxArt}<b>暂无接收</b></div>`;
 return `<div class="grid"><article class="card">${rowTitle('发送文件','send',has&&!out&&!m.packing?`<div class="row">${btn('pick','添加','plus','text',0)}${btn('clear','清空','','text',0)}</div>`:'')}${left}${actions}</article>
 <article class="card">${rowTitle('接收文件','recv',btn('history','记录','history','text'))}${receive}</article></div>`
}
let layoutSize=({3:3,5:5,free:0})[preference('screenGridSize','3')]??3,gridDrag=null,canvasPan=null;
let canvasView={x:0,y:0,z:1};
const peerKey=ip=>'peer:'+ip;
function relativeSide(x,y,fallback){
 if(!Number.isFinite(x)||!Number.isFinite(y)||Math.hypot(x,y)<1)return fallback;
 if(Math.abs(x)*2<Math.abs(y))x=0;
 if(Math.abs(y)*2<Math.abs(x))y=0;
 const h=x<0?'left':x>0?'right':'',v=y<0?'top':y>0?'bottom':'';
 return [v,h].filter(Boolean).join('-')||fallback
}
function slotSide(home,peer,size,fallback){
 if(!Number.isInteger(home)||!Number.isInteger(peer)||home<0||peer<0||home===peer)return fallback;
 return relativeSide(peer%size-home%size,Math.floor(peer/size)-Math.floor(home/size),fallback)
}
const canvasLimit=v=>Math.round(Math.max(-1000000,Math.min(1000000,v)));
function canvasBoard(){
 const devices=layoutDevices(),points=new Map();
 let saved=[];
 try{saved=JSON.parse(preference('layout.free','[]'))}catch{}
 if(Array.isArray(saved)) for(const entry of saved.slice(0,240)){
   if(!Array.isArray(entry)||entry.length!==3)continue;
   const [id,x,y]=entry;
   if(typeof id==='string'&&id.length<=280&&(id==='home'||id==='placeholder'||id.startsWith('peer:'))
      &&Number.isFinite(x)&&Number.isFinite(y)&&!points.has(id)
      &&(id!=='placeholder'||devices.has(id)))points.set(id,[canvasLimit(x),canvasLimit(y)])
 }
 if(!points.has('home'))points.set('home',[0,0]);
 const active=ready()?peerKey(m.link.addr):null, home=points.get('home');
 let index=0;
 for(const id of devices.keys()){
   if(points.has(id))continue;
   let x,y;
   do{x=home[0]+170+(index%4)*160;y=home[1]+Math.floor(index++/4)*90}
   while([...points.values()].some(([a,b])=>Math.abs(a-x)<132&&Math.abs(b-y)<62));
   points.set(id,[x,y])
 }
 return {devices,points,active}
}
function canvasDirection(board,fallback){
 const home=board.points.get('home'),peer=board.points.get(board.active);
 return peer?relativeSide(peer[0]-home[0],peer[1]-home[1],fallback):fallback
}
function canvasTransform(){
 const {x,y,z}=canvasView;
 return `translate(calc(50% + ${x}px),calc(50% + ${y}px)) scale(${z})`
}
function canvasDiagram(locked){
 const {devices,points,active}=canvasBoard();
 return `<div class="layoutCanvas" aria-label="无限画布：拖动空白平移，滚轮缩放">
 <div class="canvasWorld" style="transform:${canvasTransform()}">
 ${[...points].map(([id,[x,y]])=>{
   const name=id==='home'?'本机':devices.get(id)||id.slice(5);
   return `<div class="layoutCell canvasCell occupied ${id==='home'?'home':id===active?'peer connected':'peer'}"
     style="left:${x}px;top:${y}px" data-canvas-key="${esc(id)}" ${!locked?'data-move="true"':''}
     ${id===active&&m.link.trusted?'data-send-drop="true"':''} title="${esc(name)}">${i('pc')}<span>${esc(name)}</span></div>`
 }).join('')}</div></div>`
}
function updateCanvas(){
 const canvas=document.querySelector('.canvasWorld');
 if(canvas)canvas.style.transform=canvasTransform()
}
function swapCells(cells,from,to){
 if(from===to||!cells[from]||from<0||to<0||from>=cells.length||to>=cells.length)return null;
 const copy=cells.slice();
 [copy[from],copy[to]]=[copy[to],copy[from]];
 return copy
}
function layoutDevices(){
 const devices=new Map((m.peers||[]).map(p=>[peerKey(p.ip),p.name]));
 for(const e of m.book?.entries||[]){
   if(e.target.kind==='lan'&&!devices.has(peerKey(e.target.ip)))devices.set(peerKey(e.target.ip),e.alias)
 }
 if(ready())devices.set(peerKey(m.link.addr),m.link.peer);
 if(!devices.size)devices.set('placeholder','对方');
 return devices
}
function layoutState(){
 const n=layoutSize,center=Math.floor(n/2),home=center*n+center,devices=layoutDevices();
 let saved=[];
 try{saved=JSON.parse(preference('layout.'+n,'[]'))}catch{}
 const cells=Array(n*n).fill(null),seen=new Set();
 if(Array.isArray(saved)&&saved.length===cells.length){
   for(let i=0;i<cells.length;i++){
     const id=saved[i];
     if(typeof id==='string'&&id.length<=280&&(id==='home'||id==='placeholder'||id.startsWith('peer:'))&&!seen.has(id)){
       if((id==='placeholder'&&devices.has(id))||id!=='placeholder'){cells[i]=id;seen.add(id)}
     }
   }
 }
 if(!seen.has('home')){
   if(cells[home]){const free=cells.indexOf(null);if(free>=0)cells[free]=cells[home]}
   cells[home]='home'
 }
 const active=ready()?peerKey(m.link.addr):null;
 const order=[...(active?[active]:[]),...[...devices.keys()].filter(id=>id!==active)];
 const source=positions[side]?.[0]?side:'right',pivot=cells.indexOf('home');
 const dx=source.includes('left')?-1:source.includes('right')?1:0;
 const dy=source.includes('top')?-1:source.includes('bottom')?1:0;
 const tx=pivot%n+dx,ty=Math.floor(pivot/n)+dy;
 const preferred=tx>=0&&ty>=0&&tx<n&&ty<n?ty*n+tx:-1;
 const candidates=Array.from({length:n*n},(_,i)=>i).sort((a,b)=>{
   if(a===preferred||b===preferred)return a===preferred?-1:1;
   const distance=i=>Math.abs(i%n-pivot%n)+Math.abs(Math.floor(i/n)-Math.floor(pivot/n));
   return distance(a)-distance(b)||a-b
 });
 for(const id of order){
   if(cells.includes(id))continue;
   let index=candidates.find(i=>!cells[i]);
   if(index===undefined&&id===active)index=candidates.find(i=>cells[i]!=='home'&&!devices.has(cells[i]));
   if(index!==undefined)cells[index]=id
 }
 return {n,cells,devices,active}
}
function layoutDiagram(board,locked){
 const {n,cells,devices,active}=board;
 return `<div class="layoutGrid" style="--cells:${n}" aria-label="${n}×${n} 屏幕布局，拖动设备交换位置">
 ${cells.map((id,index)=>{
   const name=id==='home'?'本机':id?devices.get(id)||id.slice(5):'';
   const kind=id==='home'?'home':id===active?'peer connected':id?'peer':'';
   return `<div class="layoutCell ${id?'occupied':''} ${kind}" data-cell="${index}" ${id?`data-layout-key="${esc(id)}"`:''} ${id&&!locked?'data-move="true"':''}
      ${id&&id===active&&m.link.trusted?'data-send-drop="true"':''} title="${esc(name||'空位')}">
      ${id?i('pc')+'<span>'+esc(name)+'</span>':''}</div>`
 }).join('')}</div>`
}
function keyPage(){
 const k=m.sharing,l=m.link,edge=k?.side?.startsWith('edge-');
 const locked=!!k,passive=k?.phase==='receiving';
 const enabled=!l.mobile&&ready()&&(!k||edge&&!passive);
 return `<section class="sheet keySheet crossPage"><div class="space"><b>鼠标跨屏</b>
 <button class="toggle big" role="switch" aria-checked="${!!edge}" aria-label="鼠标跨屏" data-op="${edge?'stop':'edge'}" data-id="${k?.id||0}" ${enabled?'':'disabled'}><span></span></button>
 </div>${layoutSize?layoutDiagram(layoutState(),locked):canvasDiagram(locked)}
 <div class="space gridOptions"><small>${ready()?'当前连接：'+esc(l.peer):'先到「连接」选择一台设备'}</small>
 <div class="row">${[[3,'3×3'],[5,'5×5'],[0,'无限画布']].map(([n,label])=>btn('gridSize',label,'',n===layoutSize?'primary tiny':'white tiny',n,locked)).join('')}
 ${!layoutSize?btn('canvasReset','归位','','white tiny'):''}</div></div>
 <p class="fine muted">${locked?'停止共享后可移动设备。':layoutSize?'拖动本机或对方交换格子。拖文件到已授权的对方格可发送。':'拖动设备自由摆放。拖空白处平移，滚轮缩放。两台设备相对位置决定跨屏方向。'}</p></section>`
}
document.addEventListener('pointerdown',e=>{
 if(e.button!==0||!e.isPrimary)return;
 const from=e.target.closest('.layoutCell[data-move]');
 const canvas=e.target.closest('.layoutCanvas');
 if(!from&&canvas&&!e.target.closest('.layoutCell')){
   canvasPan={id:e.pointerId,canvas,x:e.clientX,y:e.clientY,view:{...canvasView}};
   canvas.setPointerCapture(e.pointerId);return
 }
 if(!from||m?.sharing)return;
 const free=Boolean(canvas);
 gridDrag={id:e.pointerId,from:Number(from.dataset.cell),element:from,
     snapshot:free?canvasBoard():layoutState(),free, key:from.dataset.canvasKey,scale:canvasView.z,
     x:e.clientX,y:e.clientY,rect:from.getBoundingClientRect(),frame:0};
 from.setPointerCapture(e.pointerId)
});
function gridSlot(x,y){
 return document.elementFromPoint(x,y)?.closest('.layoutCell')
}
function dragPreview(state,x,y){
 if(!state.ghost){
   if(Math.hypot(x-state.x,y-state.y)<=5)return;
   const ghost=state.element.cloneNode(true);
   ghost.className+=' layoutGhost';
   ghost.removeAttribute('data-send-drop');ghost.removeAttribute('data-move');ghost.removeAttribute('data-layout-key');
   ghost.setAttribute('aria-hidden','true');
   Object.assign(ghost.style,{left:state.rect.left+'px',top:state.rect.top+'px',width:state.rect.width+'px',height:state.rect.height+'px'});
   document.body.appendChild(ghost);state.ghost=ghost;
   state.element.classList.add('layoutOrigin');
 }
 state.ghost.style.transform='translate3d('+(x-state.x)+'px,'+(y-state.y)+'px,0)';
 const target=state.free?null:gridSlot(x,y);
 if(target===state.hover)return;
 state.hover?.classList.remove('dropTarget');
 state.hover=target;target?.classList.add('dropTarget')
}
function finishGridDrag(){
 const d=gridDrag;if(!d)return;
 gridDrag=null;cancelAnimationFrame(d.frame);
 d.hover?.classList.remove('dropTarget');
 d.element.classList.remove('layoutOrigin');d.ghost?.remove();
 if(d.element.hasPointerCapture(d.id))d.element.releasePointerCapture(d.id)
}
document.addEventListener('pointermove',e=>{
 const p=canvasPan;
 if(p?.id===e.pointerId){
   canvasView.x=canvasLimit(p.view.x+e.clientX-p.x);
   canvasView.y=canvasLimit(p.view.y+e.clientY-p.y);
   updateCanvas();return
 }
 const d=gridDrag;if(d?.id!==e.pointerId)return;
 d.latest=[e.clientX,e.clientY];
 if(!d.frame)d.frame=requestAnimationFrame(()=>{
   d.frame=0;
   if(gridDrag===d)dragPreview(d,...d.latest)
 })
});
for(const type of ['pointerup','pointercancel','lostpointercapture'])document.addEventListener(type,e=>{
 if(canvasPan?.id===e.pointerId){canvasPan=null;return}
 const start=gridDrag;
 if(start?.id!==e.pointerId)return;
 if(start.free){
   const canvas=start.element.closest('.layoutCanvas'),box=canvas?.getBoundingClientRect();
   const inside=box&&e.clientX>=box.left&&e.clientX<=box.right&&e.clientY>=box.top&&e.clientY<=box.bottom;
   if(type==='pointerup'&&inside&&!m?.sharing&&Math.hypot(e.clientX-start.x,e.clientY-start.y)>5){
     const [x,y]=start.snapshot.points.get(start.key);
     start.snapshot.points.set(start.key,[canvasLimit(x+(e.clientX-start.x)/start.scale),canvasLimit(y+(e.clientY-start.y)/start.scale)]);
     savePreference('layout.free',JSON.stringify([...start.snapshot.points].slice(0,240).map(([id,point])=>[id,...point])))
   }
   finishGridDrag();render();return
 }
 const target=gridSlot(e.clientX,e.clientY);
 const changed=type==='pointerup'&&target&&!m?.sharing&&Math.hypot(e.clientX-start.x,e.clientY-start.y)>5
   ?swapCells(start.snapshot.cells,start.from,Number(target.dataset.cell)):null;
 const previous=new Map();
 if(changed&&animated()){
   for(const cell of document.querySelectorAll('.layoutCell[data-layout-key]')){
      previous.set(cell.dataset.layoutKey,cell===start.element&&start.ghost
        ?start.ghost.getBoundingClientRect():cell.getBoundingClientRect())
   }
 }
 finishGridDrag();
 if(changed)savePreference('layout.'+start.snapshot.n,JSON.stringify(changed));
 render();
 if(previous.size)for(const cell of document.querySelectorAll('.layoutCell[data-layout-key]')){
   const before=previous.get(cell.dataset.layoutKey),after=cell.getBoundingClientRect();
   if(before&&(Math.abs(before.x-after.x)>2||Math.abs(before.y-after.y)>2)){
     animateOnce(cell,[{translate:(before.x-after.x)+'px '+(before.y-after.y)+'px'},{translate:'0 0'}],
       {duration:160,easing:'cubic-bezier(.22,.74,.26,1)'})
   }
 }
},true);
document.addEventListener('wheel',e=>{
 const canvas=e.target.closest('.layoutCanvas');
 if(!canvas||gridDrag||canvasPan||e.ctrlKey)return;
 e.preventDefault();
 const box=canvas.getBoundingClientRect(),x=e.clientX-box.left-box.width/2,y=e.clientY-box.top-box.height/2;
 const z=Math.max(.25,Math.min(2.5,canvasView.z*Math.exp(-Math.max(-100,Math.min(100,e.deltaY))*.003)));
 const scale=z/canvasView.z;
 canvasView={z,x:canvasLimit(x-(x-canvasView.x)*scale),y:canvasLimit(y-(y-canvasView.y)*scale)};
 updateCanvas()
},{passive:false});
window.addEventListener('blur',()=>{if(gridDrag||canvasPan){canvasPan=null;finishGridDrag();render()}});
function connectPage(){
 const l=m.link,peers=m.peers||[],connected=ready(),locked=!!l.phase,visible=m.config.visible;
 const name=connected?l.peer:({approve:'收到连接请求',awaitApproval:'等待授权',verify:'核对验证码',accountCheck:'验证账号'})[l.phase]||'连接中…';
 const detail=connected?[l.route,l.encrypted?'已加密':'',l.round_trip_ms!=null?l.round_trip_ms+' ms':''].filter(Boolean).join(' · '):l.addr;
 return `<div class="rows connectDashboard">
 <section class="sheet localDevice">
 ${rowTitle('本机','pc',btn(visible?'hide':'show',visible?'在线':'离线',visible?'check':'wifi','white tiny',0,locked))}
 <div class="deviceCredentials">
 <div><small>设备 ID</small><span class="idLine"><b id="myId" class="selectable">${m.device_id?esc(spaced(m.device_id)):'—'}</b>${m.device_id?btn('copyId','复制 ID','copy','icon labelOff'):''}</span></div>
 <div><small>连接密码</small>${btn('hostPassword',m.config.password?'已设置':'未设置','lock','white tiny',0,locked)}</div>
 </div>${nicChips()}
 </section>
 <section class="sheet">
 ${rowTitle('连接设备','link',locked?'':btn('relay','中继','relay','white tiny'))}
 ${locked?`<div class="row deviceLine"><span class="square">${i(l.mobile?'phone':'pc')}</span><div class="grow">${text(name)}<small>${esc(detail)}</small></div>${btn('quit',connected?'断开':'取消','','white tiny')}</div>
 ${connected?`<div class="buttons">${btn('remote',l.mobile?'查看手机':'远程桌面','remote','primary')}${btn('files','文件','files','white')}${l.mobile?'':btn('keys','鼠标跨屏','keys','white')}<span class="row clipStatus" title="${esc(clipLabel())}">剪贴板 ${clipToggle()}</span></div>`:''}`:
 `<form id="directConnect" class="directConnect"><input id="connectAddress" aria-label="对方 IP" placeholder="对方 IP" value="${esc(addressDraft)}" maxlength="128" autocomplete="off" spellcheck="false"><input id="connectPassword" aria-label="连接密码（可选）" placeholder="连接密码（可选）" type="password" maxlength="64" autocomplete="off" value="${esc(dialPassword)}"><button type="submit" class="primary">连接</button></form>`}
 </section>
 <section class="sheet connectionList">
 ${rowTitle('附近设备','wifi',btn('repairDirect','快速修复','tools','white tiny',0,locked))}
 ${peers.length?peers.map(p=>`<div class="row deviceLine"><span class="square">${i('pc')}</span><div class="grow"><b>${esc(p.name)}</b><small>${esc(p.route+' · '+p.ip)}</small></div>${btn('direct','连接','link','white tiny',p.ip,locked)}</div>`).join(''):`<p class="fine muted">未发现设备</p>`}
 </section>
 ${connected&&l.trusted?`<section class="sheet inlineDrop" data-send-drop="true">${rowTitle('拖入文件发送给 '+esc(l.peer),'send')}</section>`:''}
 </div>`
}
function sendDropAt(x,y,sid){
 if(!m||m.sid!==sid||!ready()||!m.link.trusted||dialogKey||m.mini)return false;
 const ratio=window.devicePixelRatio||1;
 return !!document.elementFromPoint(x/ratio,y/ratio)?.closest('[data-send-drop=true]')
}
const remotePending=k=>['view','phone'].includes(k?.side)&&['asking','sending'].includes(k.phase);
const live=k=>remotePending(k)&&k.phase==='sending';
function selectedScreen(){
 return m.screen_selection?(m.screens||[]).find(s=>s.id===m.screen_selection):null
}
function screenLabel(){
 return selectedScreen()?.label||(m.screen_selection?'所选显示器不可用':'当前主显示器')
}
function screenOption(){
 const id=m.screen_selection||'',selected=selectedScreen();
 return `<label>共享屏幕<select id="screenChoice" ${(!m.screens?.length||m.sharing||m.unattended_seconds)?'disabled':''}>
   <option value="" ${id?'':'selected'}>主显示器</option>
   ${id&&!selected?`<option value="${esc(id)}" selected disabled>已断开</option>`:''}
   ${(m.screens||[]).map(s=>`<option value="${esc(s.id)}" ${s.id===id?'selected':''}>${esc(s.label)}${s.primary?' · 主屏':''}</option>`).join('')}
 </select></label>`
}
function syncViewerControls(k){
 if(!live(k))return;
 const caps=m.link.extra?.caps||{},view=m.link.extra?.view||{};
 put('viewerMode',k.side==='view'&&caps.picture_mode?`<label class="ratePicker"><span>传输</span><select id="remotePicture" aria-label="画面模式"><option value="snapshot">截图 · 点按</option><option value="stream">流式 · MJPEG</option></select></label>`:'');
 const mode=$('remotePicture'),snapshot=snapshotMode();
 const selected=snapshot?'snapshot':'stream';
 if(mode&&mode.dataset.applied!==selected){mode.dataset.applied=selected;mode.value=selected}
 $('viewer')?.classList.toggle('snapshot',!!snapshot);
 put('viewerRate',caps.frame_rate?`<form id="remoteFrameRate" class="ratePicker"><label for="remoteFps">帧率</label><input id="remoteFps" type="text" inputmode="numeric" maxlength="3" placeholder="自动" aria-label="帧率上限，留空为自动" autocomplete="off"><span>fps</span><button type="submit" class="white tiny">应用</button></form>`:'');
 const select=$('remoteFps'),rate=view.frame_rate||'auto';
 if(select&&select.dataset.applied!==rate){
   select.dataset.applied=rate;
   select.value=rate==='auto'?'':rate;
   select.removeAttribute('aria-invalid');
 }
 if(k.side!=='view')return;
 put('viewerResolution',caps.desktop&&caps.resolution?`<label class="ratePicker"><span>分辨率</span><select id="remoteResolution" aria-label="发送分辨率">${resolutions.map(([value,label])=>`<option value="${value}">${label}</option>`).join('')}</select></label>`:'');
 const res=$('remoteResolution'),applied=view.resolution||'auto';
 if(res&&res.dataset.applied!==applied){res.dataset.applied=applied;res.value=applied}
 put('viewerBitrate',caps.desktop&&caps.video_bitrate?'<form id="remoteVideoBitrate" class="ratePicker"><label for="remoteBitrate">码率</label><input id="remoteBitrate" type="text" inputmode="numeric" maxlength="5" placeholder="自动" aria-label="JPEG 码率上限，留空为自动" autocomplete="off"><span>kbps</span><button type="submit" class="white tiny">应用</button></form>':'');
 const bitrate=$('remoteBitrate'),appliedBitrate=String(view.bitrate||'');
 if(bitrate&&bitrate.dataset.applied!==appliedBitrate){
   bitrate.dataset.applied=appliedBitrate;
   bitrate.value=appliedBitrate;
   bitrate.removeAttribute('aria-invalid');
 }
 const audioStatus=view.audio_active?'关闭声音':view.audio_requested?'取消听声请求':'听声音';
 put('viewerAudio',caps.audio?btn('audioPlayback',audioStatus,'','white tiny'):'' );
 const quality=view.quality||'balanced';
 const qualityHtml=caps.desktop?`<div class="qualityGroup" role="group" aria-label="画质模式">${qualities.map(([q,label])=>`<button data-op="quality" data-id="${q}" class="${quality===q?'on':''}" aria-pressed="${quality===q}" title="画质：${label}">${label}</button>`).join('')}</div>`:'';
 if($('viewerQuality'))put('viewerQuality',qualityHtml);
 const displays=Array.isArray(view.displays)?view.displays:[];
 const displayHtml=caps.desktop&&displays.length>1?`<select id="remoteDisplay" aria-label="切换远程显示器" title="切换远程显示器">${displays.map((label,idx)=>`<option value="${idx}" ${idx===view.current?'selected':''}>${esc(label)}</option>`).join('')}</select>`:'';
 if($('viewerDisplay'))put('viewerDisplay',displayHtml);
 const direct=$('viewerDirect');
 if(direct){
   direct.hidden=!caps.desktop;
   const input=$('directText');
   if(input&&input.value!==directDraft)input.value=directDraft;
 }
}
function remotePage(){
 const k=m.sharing,l=m.link,phone=k?.side==='phone',caps=l.extra?.caps||{};
 if(live(k))return `<section class="remote" id="viewer" data-session="${m.sid}-${k.id}">
 <div class="space viewerTop"><div class="row grow"><span class="dot"></span>${text(l.peer,'grow')}<small id="frameState">等待首帧</small></div>${phone&&k.touch?`<div class="phoneNav">${btn('phoneNav','返回','back','white tiny','back',true)}${btn('phoneNav','主页','home','white tiny','home',true)}</div>`:''}<div id="viewerAudio"></div>${btn('fullscreen','放大画面','restore','white tiny')}${btn('stop','结束远控','stop','danger tiny',k.id)}</div>
 <div class="viewerBar" id="viewerControls"><div class="remoteTools"><div id="viewerMode"></div><div id="viewerRate"></div>${phone?'':`<div id="viewerResolution"></div><div id="viewerBitrate"></div><div id="viewerQuality" class="qualityWrap"></div><div id="viewerDisplay" class="displayWrap"></div><div class="shortcutGroup" role="group" aria-label="常用快捷键">${remoteShortcuts.map(([id,label])=>btn('remoteKey',label,'','white tiny',id,true)).join('')}</div>`}</div>${phone?'':`<div class="directRow" id="viewerDirect" ${caps.desktop?'':'hidden'}><input id="directText" type="text" maxlength="256" autocomplete="off" spellcheck="false" placeholder="直接输入中文或符号" aria-label="直接输入中文或符号">${btn('sendDirect','直接输入','','primary tiny',0,true)}</div>`}</div>
 <div class="viewport"><p>等待对方共享画面…</p><div class="frameStage"><div class="surface" id="surface"><img id="displayFrame" tabindex="-1" alt="远程画面" draggable="false"><svg id="cursor" width="18" height="23" viewBox="0 0 18 23"><path d="M1 1V19L6 15L10 22L14 20L10 13H17Z" stroke="white" stroke-width="1.5" fill="#17282e"/></svg></div></div></div>
 <div id="viewerStats" class="viewerStats" aria-label="接收统计" title="往返延迟为应用会话探测，不等于画面延迟。JPEG 负载不含协议开销。" hidden></div>
 <div class="viewerFooter"><div class="viewerLocalActions" role="group" aria-label="观看选项"><button class="white tiny" data-op="viewScale" aria-pressed="false">1:1</button>${(!phone||k.touch)?'<button class="white tiny" data-op="viewOnly" aria-pressed="false">仅观看</button>':''}${phone?'':'<button class="white tiny" data-op="viewCursor" aria-pressed="false">隐藏光标</button>'}<button class="white tiny" data-op="viewTools" aria-pressed="true">工具</button><button class="white tiny" data-op="viewStats" aria-pressed="false">统计</button></div></div></section>`;
 const ask=remotePending(k)&&k.phase==='asking',receiving=k?.side==='view'&&k.phase==='receiving';
 const main=ask?btn('stop','取消请求','stop','white',k.id):receiving?btn('stop','停止共享','stop','danger',k.id):!ready()?btn('connect','连接设备','link','primary',0,!!l.phase):btn('viewRequest',l.mobile?'查看手机':'开始远控',l.mobile?'phone':'remote','primary',0,!!k);
 const title=ask?'正在打开…':receiving?'共享中':ready()?l.peer:'远程桌面';
 const desc=receiving?'按 Esc 停止':k&&!ask?'先结束当前共享':l.mobile?'查看或操作手机':ready()?esc(l.route+' · '+l.addr):'Windows · Android';
 return `<div class="rows"><section class="hero remoteCover"><div class="intro"><div class="tag"><span class="dot"></span>${ready()?esc(l.route):'Windows · Android'}</div><h2>${text(title)}</h2><p>${desc}</p><div class="buttons">${main}${l.phase?'':btn('usbPhone','USB 控制手机','phone','white')+btn('relay','自建中继','relay','white')}</div></div><div class="art">${art}</div></section>
 ${l.mobile?'':`<section class="sheet remoteNotes">${screenOption()}</section>`}</div>`
}
let lastPoint=-Infinity,scheduled=0,frameTimer=0,frameLoad=null,queuedFrame=null,leaving=false;
let statsTimer=0,screenSwap=null;
// BEGIN VIEWER MEASUREMENT
class ViewerMeter {
 reset(now){this.since=now;this.frames=0;this.bytes=0;this.last=null;this.gaps=[]}
 record(bytes,now){
   this.frames++;this.bytes+=bytes;
   if(!Number.isFinite(now))return;
   if(this.last!==null&&now>=this.last&&this.gaps.length<256)this.gaps.push(now-this.last);
   this.last=now;
 }
 sample(now){
   const elapsed=now-this.since;
   if(!Number.isFinite(elapsed)||elapsed<=0)return null;
   const result={fps:this.frames*1000/elapsed,kib:this.bytes*1000/(1024*elapsed)};
   if(this.gaps.length){
     this.gaps.sort((a,b)=>a-b);
     result.gap95=this.gaps[Math.ceil(this.gaps.length*.95)-1];
   }
   const last=this.last;
   this.reset(now);this.last=last;
   return result;
 }
}
function nativeFrameWidth(width,dpr){return width/(dpr>0&&Number.isFinite(dpr)?dpr:1)}
// END VIEWER MEASUREMENT
function viewGeometry(img){
 if(!img?.naturalHeight)return;
 const ratio=img.naturalWidth/img.naturalHeight,width=nativeFrameWidth(img.naturalWidth,window.devicePixelRatio);
 if(img.ratio!==ratio){img.ratio=ratio;img.parentElement.style.setProperty('--ratio',ratio)}
 if(img.pixelWidth!==width){img.pixelWidth=width;img.parentElement.style.setProperty('--pixel-width',width+'px')}
}
function paintViewerStats(now=performance.now()){
 const stats=$('viewerStats'),img=$('displayFrame');
 if(!stats||stats.hidden||!img?.meter)return;
 const route=[m?.link?.route||'当前连接',m?.link?.round_trip_ms==null?'':m.link.round_trip_ms+' ms 往返'].filter(Boolean).join(' · ');
 const sampled=img.meter.sample(now);
 stats.textContent=$('viewer')?.classList.contains('loaded')&&img.naturalHeight
   ?[route,img.naturalWidth+'×'+img.naturalHeight,sampled?sampled.fps.toFixed(1)+' fps 解码 · '+sampled.kib.toFixed(1)+' KiB/s '+(img.videoCodec==='h264'?'H.264':'JPEG')+(sampled.gap95==null?'':' · 解码间隔 P95 '+sampled.gap95.toFixed(1)+' ms'):'采样中'].join(' · ')
   :route+' · 等待有效画面';
}
const pointQueue=[];
const viewingOnly=()=>$('viewer')?.classList.contains('viewOnly');
const focusLive=()=>!viewingOnly()&&live(m?.sharing)&&!screenSwap&&!leaving&&tab==='remote'&&!m.mini&&document.hasFocus()&&!document.hidden&&document.activeElement===$('displayFrame')&&!dialogKey&&$('viewer')?.classList.contains('loaded');
const viewerReady=()=>!viewingOnly()&&!screenSwap&&!leaving&&live(m?.sharing)&&m.sharing.side==='view'&&tab==='remote'&&!m.mini&&!dialogKey&&!!$('viewer')?.classList.contains('loaded');
function inputMsg(event){
 if(!leaving&&(!viewingOnly()||event==='release')&&live(m?.sharing)&&m.sharing.side==='view')send('viewInput',{id:m.sharing.id,value:JSON.stringify(event)})
}
function finishFrame(load){
 if(!load||frameLoad!==load)return;
 frameLoad=null;clearTimeout(load.timeout);
 if(load.url)URL.revokeObjectURL(load.url)
 if(queuedFrame){
   const next=queuedFrame;queuedFrame=null;
   queueMicrotask(()=>window.frame(...next))
 }
}
function finishScreenSwap(){
 if(screenSwap){clearTimeout(screenSwap.timer);screenSwap=null}
}
function resetView(){
 finishScreenSwap();queuedFrame=null;
 clearTimeout(scheduled);scheduled=0;pointQueue.length=0;
 clearTimeout(frameTimer);
  clearInterval(statsTimer);statsTimer=0;
 const img=$('displayFrame');
 if(frameLoad){frameLoad.abort.abort();finishFrame(frameLoad)}
 if(img){img.onblur=img.onerror=img.onload=null;img.removeAttribute('src')}
}
function releaseView(){
 clearTimeout(scheduled);scheduled=0;pointQueue.length=0;
 inputMsg('release')
}
function leaveView(){
 if(leaving||!remotePending(m?.sharing))return;
 resetView();releaseView();leaving=true;$('displayFrame')?.blur();
 send('stop',{id:m.sharing.id})
}
// Coalesce only motion. A click/drag/key must follow its own point, even
// when the next pointer sample arrives before the 45 Hz timer fires.
function orderedInput(event){
 const tail=pointQueue.at(-1);
 if(tail)tail.after.push(event);else inputMsg(event)
}
function framePoint(img,e,clamp){
 const r=img.getBoundingClientRect();
 if(!r.width||!r.height)return null;
 const x=(e.clientX-r.left)/r.width,y=(e.clientY-r.top)/r.height;
 if(!clamp&&!(x>=0&&x<=1&&y>=0&&y<=1))return null;
 const norm=n=>Math.round(Math.max(0,Math.min(1,n))*65535);
 return {x:norm(x),y:norm(y)}
}
function queuePoint(img,e){
 const point=framePoint(img,e,true);
 if(!point)return;
 const tail=pointQueue.at(-1);
 if(tail&&!tail.after.length)tail.point=point;
 else if(pointQueue.length<12)pointQueue.push({point,after:[]});
 else{img.blur();return}
 if(!scheduled)pumpPoint()
}
function pumpPoint(){
 scheduled=0;
 if(!pointQueue.length||!focusLive()){pointQueue.length=0;return}
 const wait=1000/45-(performance.now()-lastPoint);
 if(wait>0){scheduled=setTimeout(pumpPoint,Math.ceil(wait));return}
 const {point,after}=pointQueue.shift();
 lastPoint=performance.now();inputMsg({point});after.forEach(inputMsg);
 if(pointQueue.length)scheduled=setTimeout(pumpPoint,Math.ceil(1000/45))
}
function bindViewer(){
 const img=$('displayFrame'),viewer=$('viewer');
 if(!img||img.bound)return;
 img.bound=true;lastPoint=-Infinity;
  img.meter=new ViewerMeter();img.meter.reset(performance.now());
 const phone=m.sharing.side==='phone';
 syncViewerControls(m.sharing);
 const state=()=>$('frameState').textContent=phone?(m.sharing.touch?'手机触控':'仅查看'):focusLive()?'正在控制':'单击画面控制';
 const stale=()=>{
   if(!img.isConnected)return;
   img.jpegTag=null;
   img.blur();viewer.classList.remove('loaded');
   viewer.querySelectorAll('[data-op=phoneNav],[data-op=remoteKey],[data-op=sendDirect]').forEach(b=>b.disabled=true);
   $('frameState').textContent='输入已暂停';
   img.meter.reset(performance.now());paintViewerStats();
   viewer.querySelector('.viewport p').textContent='画面中断，正在等待恢复…'
 };
 img.onerror=()=>{finishFrame(frameLoad);stale()};
 img.frameSeen=(x,y)=>{
   clearTimeout(frameTimer);frameTimer=setTimeout(stale,5000);
   viewGeometry(img);
   if(!phone){const pointer=$('cursor');pointer.style.left=(x*100/65535)+'%';pointer.style.top=(y*100/65535)+'%'}
   if(viewer.classList.contains('loaded'))return;
   viewer.classList.add('loaded');state();
   if(phone&&m.sharing?.touch)viewer.querySelectorAll('[data-op=phoneNav]').forEach(b=>b.disabled=false);
   if(!phone)viewer.querySelectorAll('[data-op=remoteKey],[data-op=sendDirect]').forEach(b=>b.disabled=false)
 };
 img.onload=()=>{
   const load=frameLoad;
   if(load?.img!==img||load.url!==img.src||!img.isConnected||!img.naturalHeight)return;
   finishFrame(load);
   img.jpegTag=load.tag;
   img.videoCodec=load.codec;
   if(statsTimer)img.meter.record(load.codec==='h264'&&Number.isFinite(load.encodedBytes)&&load.encodedBytes>0?load.encodedBytes:load.bytes,performance.now());
   img.frameSeen(load.x,load.y)
 };
 let clickPress=null;
 img.onfocus=state;img.onblur=()=>{clickPress=null;releaseView();if(img.isConnected)state()};
 img.oncontextmenu=e=>e.preventDefault();
 img.ondragstart=e=>e.preventDefault();
 if(phone){
    $('cursor').hidden=true;
    $('cursor').style.display='none';
    img.classList.add('phoneFrame');
    if(!m.sharing.touch){img.style.cursor='default';return}
    // One user drag generates one bounded gesture on release. Never send keys,
    // mouse hover, incomplete presses or gestures that leave the image.
    let press=null,wheelAt=-Infinity;
    const point=e=>{
        const r=img.getBoundingClientRect();
        const x=(e.clientX-r.left)/r.width,y=(e.clientY-r.top)/r.height;
        if(!(x>=0&&x<=1&&y>=0&&y<=1))return null;
        return {x:Math.round(x*65535),y:Math.round(y*65535)}
    };
    img.onpointerdown=e=>{
        if(e.button!==0||!e.isPrimary||!viewer.classList.contains('loaded'))return;
        e.preventDefault();img.focus({preventScroll:true});
        const p=point(e);if(!p||!focusLive())return;
        press={p,id:e.pointerId,time:performance.now()};
        img.setPointerCapture(e.pointerId)
    };
    img.onpointercancel=img.onlostpointercapture=img.onblur=()=>{press=null};
    img.onpointerup=e=>{
        const a=press;press=null;
        if(!a||e.pointerId!==a.id||!focusLive()||!m.sharing.touch)return;
        const p=point(e),dt=performance.now()-a.time;if(!p||dt>1800)return;
        const g={...a.p,toX:p.x,toY:p.y,ms:Math.round(Math.max(60,Math.min(650,dt)))};
        send('phoneTouch',{id:m.sharing.id,value:JSON.stringify(g)})
    };
    img.addEventListener('wheel',e=>{
        if(!focusLive()||!m.sharing.touch||press||e.ctrlKey)return;
        const p=point(e);if(!p)return;
        const axis=Math.abs(e.deltaX)>Math.abs(e.deltaY)?'x':'y';
        const delta=axis==='x'?e.deltaX:e.deltaY;
        if(!delta)return;
        e.preventDefault();
        const t=performance.now();if(t-wheelAt<210)return;wheelAt=t;
        const inner=(value,lo,hi)=>Math.max(Math.round(lo*65535),Math.min(Math.round(hi*65535),value));
        const x=inner(p.x,.28,.72),y=inner(p.y,.28,.72),step=Math.sign(delta)*15500;
        send('phoneTouch',{id:m.sharing.id,value:JSON.stringify({x,y,
            toX:axis==='x'?inner(x-step,.18,.82):x,toY:axis==='y'?inner(y-step,.18,.82):y,ms:145})})
    },{passive:false});
    return
 }
 img.onpointerdown=e=>{
   if(e.button<0||e.button>2||!e.isPrimary||!viewer.classList.contains('loaded'))return;
   e.preventDefault();img.focus({preventScroll:true});
   if(!focusLive())return;
   img.setPointerCapture(e.pointerId);
   if(snapshotMode()){
     clickPress={pointer:e.pointerId,button:e.button,x:e.clientX,y:e.clientY,moved:false};
     return
   }
   queuePoint(img,e);
   if(focusLive())orderedInput({mouse:{button:['left','middle','right'][e.button],down:true}})
 };
 const moved=(a,e)=>Math.hypot(e.clientX-a.x,e.clientY-a.y)>6;
 img.onpointermove=e=>{
   if(!e.isPrimary||!focusLive())return;
   if(snapshotMode()){
     if(clickPress?.pointer===e.pointerId&&moved(clickPress,e))clickPress.moved=true;
   }else queuePoint(img,e)
 };
 img.onpointerup=e=>{
   if(!e.isPrimary||!focusLive()||e.button<0||e.button>2)return;
   const button=['left','middle','right'][e.button];
   if(snapshotMode()){
     const a=clickPress;clickPress=null;
     const p=framePoint(img,e,false);
     if(p&&a?.pointer===e.pointerId&&a.button===e.button&&!a.moved&&!moved(a,e))
       inputMsg({click:{...p,button}});
   }else orderedInput({mouse:{button,down:false}})
 };
 img.onpointercancel=()=>{clickPress=null;releaseView()};
 img.onlostpointercapture=()=>{clickPress=null};
 img.addEventListener('wheel',e=>{
    if(!focusLive())return;e.preventDefault();
    const h=Math.abs(e.deltaX)>Math.abs(e.deltaY),v=h?e.deltaX:-e.deltaY;
    if(v)orderedInput({wheel:{delta:120*Math.sign(v),horizontal:h}})
 },{passive:false});
 const key=e=>{
    if(!focusLive()||e.key==='Escape'||e.metaKey||e.isComposing)return;
    let vk=e.keyCode;
    if(vk===16)vk=e.location===2?161:160;
    if(vk===17)vk=e.location===2?163:162;
    if(vk===18)vk=e.location===2?165:164;
    if(!([8,9,13,20,45,46,144,145,226].includes(vk)||[[32,40],[48,57],[65,90],[96,135],[160,165],[186,192],[219,223]].some(([a,b])=>vk>=a&&vk<=b)))return;
    e.preventDefault();e.stopPropagation();
    const extended=[163,165,111,144].includes(vk)||((vk>=33&&vk<=40||vk===45||vk===46)&&e.location!==3)||e.code==='NumpadEnter';
    orderedInput({key:{vk,extended,down:e.type==='keydown'}})
 };
 img.onkeydown=key;img.onkeyup=key
}
const wantsFrame=(sid,id)=>!screenSwap&&m?.sid===sid&&m.sharing?.id===id&&live(m.sharing)&&!m.mini&&tab==='remote'&&!leaving;
// The native slot contains only the most recent frame. One request/decode at
// a time; a slower renderer skips intervening frames instead of queuing them.
window.frame=async(sid,id)=>{
 const img=$('displayFrame');
 if(!img||document.hidden||!wantsFrame(sid,id))return;
 if(frameLoad){
   // A resource request already in flight takes the current native slot.
   // Only retain a new notification once that response has been selected.
   if(frameLoad.response)queuedFrame=[sid,id];
   return
 }
 const load={img,abort:new AbortController(),url:''};
 frameLoad=load;
 load.timeout=setTimeout(()=>{
  if(frameLoad===load){load.abort.abort();img.onerror?.()}
 },2000);
 try{
   const headers=img.jpegTag?{'X-Linkloom-Jpeg':img.jpegTag}:{};
   const response=await fetch(`/frame/${sid}/${id}`,{cache:'no-store',mode:'same-origin',signal:load.abort.signal,headers});
   if(frameLoad!==load||!img.isConnected||!wantsFrame(sid,id)){finishFrame(load);return}
   load.response=true;
   load.tag=response.headers.get('X-Linkloom-Jpeg');
   load.codec=response.headers.get('X-Linkloom-Codec')||'jpeg';
   load.encodedBytes=Number(response.headers.get('X-Linkloom-Encoded-Bytes'));
   load.x=Number(response.headers.get('X-Linkloom-X'));
   load.y=Number(response.headers.get('X-Linkloom-Y'));
   if(response.status===204){
     finishFrame(load);
     if(load.tag&&load.tag===img.jpegTag)img.frameSeen(load.x,load.y);
     return
   }
   if(!response.ok)throw new Error('Frame unavailable');
   const blob=await response.blob();
   if(frameLoad!==load||!img.isConnected||!wantsFrame(sid,id)){finishFrame(load);return}
   load.bytes=blob.size;load.url=URL.createObjectURL(blob);img.src=load.url;
 }catch{if(frameLoad===load)img.onerror?.()}
};
window.addEventListener('blur',()=>{if(live(m?.sharing))$('displayFrame')?.blur()});
window.addEventListener('resize',()=>{if(live(m?.sharing))viewGeometry($('displayFrame'))});
document.addEventListener('visibilitychange',()=>{
 if(!document.hidden)return;
 cancelMotion();if(live(m?.sharing))$('displayFrame')?.blur()
});
document.addEventListener('keydown',e=>{
 if(e.key==='Escape'&&remotePending(m?.sharing)){e.preventDefault();leaveView()}
},true);
function relayHelp(){
 return `<details class="deploy"><summary>如何部署中继？</summary><p>将中继程序放到两端均能访问的服务器，仅向必要来源开放 TCP 47831。在中继目录的 PowerShell 中运行：</p><pre class="selectable">$env:LINKLOOM_RELAY_SECRET = .&#92;linkloom-relay.exe keygen
$env:LINKLOOM_RELAY_SECRET
.&#92;linkloom-relay.exe 0.0.0.0:47831</pre><p>第二行会显示密钥。请私下分发给双方，不要截图或公开。客户端填写服务器实际地址与端口，不要填 0.0.0.0。Linux 部署及 CLI 自动化示例请查看中继包内的 README.md 和 AGENTS.md。</p></details>`
}
function historyPage(){
 return `<div class="sheet history">${rowTitle('本次运行 · '+m.history.length+' 条','history',m.history.length?btn('erase','清空记录','','text'):'')}${m.history.length?m.history.map((r,index)=>`<div class="row"><span class="square ${r.sent?'':'blue'}">${i(r.sent?'send':'recv')}</span><div class="grow"><b>${text(r.items[0].name+(r.items.length>1?' 等 '+r.items.length+' 项':''))}</b><small>${r.sent?'发给':'来自'} ${esc(r.peer)} · ${sizes(r.total)} · ${new Date(r.when).toLocaleTimeString('zh-CN')}</small></div>${text(r.result,r.result==='完成'?'badge':'bad grow right')}${btn('detail','详情','','text',index)}</div>`).join(''):`<div class="empty" style="min-height:290px">${boxArt}<b>还没有传输记录</b><small>这里只保留本次运行的最近 50 条记录</small></div>`}</div>`
}
function networkSummary(){
 const busy=!!m.net_busy,report=m.net_report||'';
 return `<div class="fixbox">
   <div class="space"><b>${i('wifi')} 本机网络</b>${btn('diagnose','详细检测','tools','white tiny',0,busy||!!m.link.phase)}</div>
   <p class="selectable">${m.nics.map(n=>esc(n.route+' · '+n.ip)).join('<br>')||'未发现可用的局域网 IPv4，请检查网络连接。'}</p>
   ${busy?'<div class="sweep"></div>':''}${report?`<pre class="netReport selectable">${esc(report)}</pre>`:''}
   <p>${!m.config.visible?'本机未开启可见性，请到「设置 → 网络与诊断」打开。':esc(m.listen_error||m.discovery_error||'诊断只读，无需管理员权限。可用另一端手动连接本机 IP，确认是哪一端的入站连接受阻。')}</p>
   </div>`
}
function appearance(){
 return `<section class="sheet looks">${rowTitle('主题色彩','palette',`<small>${theme==='auto'?'当前 · '+themes[systemSkin()]:'仅保存在本机'}</small>`)}
 <div class="palette">${Object.entries(themes).map(([id,name])=>`
  <button class="swatch" data-op="theme" data-id="${id}" aria-pressed="${id===theme}" aria-label="${name}">
    <span class="sample ${id==='auto'?'system':''}" data-skin="${id==='auto'?systemSkin():id}" aria-hidden="true">
      <span class="sampleMenu"></span><span class="sampleScene"><svg viewBox="0 0 120 64" preserveAspectRatio="none"><circle cx="90" cy="21" r="11" fill="var(--sun)"/><path d="M0 35Q20 17 42 29T84 36Q105 22 120 28V64H0Z" fill="var(--accent)" opacity=".4"/><path d="M0 35Q27 43 48 39T90 44Q103 52 120 49V64H0Z" fill="var(--accent)"/><path d="M0 52Q23 65 65 51T120 49V64H0Z" fill="var(--accent2)" opacity=".84"/></svg></span>
    </span><span class="swatchName">${name}${i('check')}</span>
  </button>`).join('')}</div></section>
  <section class="sheet"><div class="row"><div class="grow"><b>界面动效</b><p>页面上下切换和拖动动效由这里控制。</p></div>
   <button data-op="motion" role="switch" class="toggle" aria-checked="${animated()}" aria-label="界面动效"><span></span></button></div></section>`
}
function settings(){
 const c=m.config,l=m.link,locked=!!l.phase;
 const line=(a,b,right='')=>`<div class="row"><div class="grow"><b>${a}</b><p class="selectable">${esc(b)}</p></div>${right}</div>`;
 let content='';
 if(section==='look')content=appearance();
 if(section==='general')content=`<section class="sheet">
 ${rowTitle('此电脑','pc')}
 ${line('设备名称',c.name,btn('rename','修改','edit','white',0,locked))}
 ${m.device_id?line('设备 ID',spaced(m.device_id),btn('copyId','复制','copy','white')):''}
 ${line('本机连接密码',c.password?'已设置 · 密码直连自动授权':'未设置 · 接收方确认一次',btn('hostPassword','修改','lock','white',0,locked))}
 ${line('接收文件夹',c.dir,btn('open','打开','folder','white')+btn('dir','更改','','white',0,!!m.incoming))}
 ${line('小组件','收起至桌面悬浮窗',btn('mini','收起','mini','white'))}
 </section><section class="sheet">
 ${line('连屿 '+(m.update?.current||''),m.update?.next?'发现 '+m.update.next.version+' · '+m.update.status:m.update?.status||'从 GitHub 检查更新',
     btn('updateCheck','检查更新','link','white',0,!!m.update?.busy)
     +(m.update?.next?btn('updateInstall','下载并安装','recv','primary',0,!!m.update.busy||locked||m.packing):''))}
 </section>`;
 if(section==='network')content=`<section class="sheet">
 ${rowTitle('网络与诊断','wifi',btn('repair','连接修复','tools','white',0,locked))}
 ${line('监听可见',c.visible?'TCP / UDP 47830':'已关闭',btn(c.visible?'hide':'show',c.visible?'已开启':'已关闭','',c.visible?'primary':'white'))}
 ${networkSummary()}
 </section><section class="sheet">
 ${line('直连 · 47830','Tailscale / ZeroTier / 局域网',btn('manual','手动连接','link','white',0,locked))}
 ${typeof m.rtc_enabled==='boolean'?line('WebRTC 局域网直连','两端均开启才会尝试',btn('rtcToggle',m.rtc_enabled?'已启用':'开启','wifi',m.rtc_enabled?'primary':'white',0,locked)):''}
 ${line('自建中继 · 47831','跨网中继',btn('relay','打开','relay','white',0,locked))}
 ${line('UDP 直连',m.udp_stun?'STUN：'+m.udp_stun:'未配置',btn('udpOpen',m.udp_stun?'修改':'配置','wifi','white',0,locked)+(m.udp_stun?btn('udpOff','关闭','','white',0,locked):''))}
 </section>`;
 if(section==='privacy')content=`<section class="sheet">${rowTitle('安全与权限','lock')}
 ${line('共享剪贴板',clipLabel(),clipToggle())}
 ${screenOption()}
 </section>`;
 if(section==='account'){
   const a=m.account||{};
   content=`<section class="sheet">${rowTitle('自建账号','link')}
   ${line(a.user?esc(a.user):(a.busy?'请求中…':'未登录'),a.user?a.origin:a.status||'')}
   <div class="buttons">${a.user?btn('accountRefresh','验证','','white',0,a.busy)+btn('accountLogout','退出','','white',0,a.busy):btn('accountOpen','登录','link','primary',0,a.busy||locked)}</div></section>`
 }
 return `<div class="preferences rows"><div class="sectionNav" role="group" aria-label="设置分类">${Object.entries(sections).map(([id,[icon,label]])=>btn('section',label,icon,section===id?'on':'',id)).join('')}</div>${content}</div>`
}
const getBook=id=>m.book?.entries?.find(d=>d.id===Number(id));
const addressFor=d=>d.target.kind==='lan'?d.target.ip:d.target.server+' · ID '+spaced(d.target.device_id);
const canWake=d=>d?.target.kind==='lan'&&!m.link.phase&&!m.sharing&&!m.unattended_seconds&&!m.book?.error&&!m.book_busy;
function bookPage(){
 const error=m.book?.error;
 const entries=m.book?.entries||[];
 const edit=!!m.sharing||!!error;
 const groups=new Map();
 for(const d of entries){
   const tag=d.tag||'';
   if(!groups.has(tag))groups.set(tag,[]);
   groups.get(tag).push(d)
 }
 const tags=[...groups.keys()].sort((a,b)=>a&&b?a.localeCompare(b,'zh-CN'):Number(!a)-Number(!b));
 const groupName=tag=>tag||'未分组';
 return `<section class="sheet book">
   ${rowTitle('本机设备簿','book',btn('bookAdd','新建收藏','plus','primary',0,edit))}
   ${error?`<div class="alert" role="status">${esc(error)} ${btn('bookReload','重新读取','restore','white tiny',0,!!m.sharing)}</div>`:''}
   <div class="bookTools">
     <label class="bookSearch">搜索<input id="bookSearch" maxlength="64" autocomplete="off" placeholder="别名、标签、IP 或设备 ID"></label>
     <label class="bookFilter">分组<select id="bookGroup"><option value="">全部设备</option>${tags.map(tag=>`<option value="g:${esc(tag)}">${esc(groupName(tag))} (${groups.get(tag).length})</option>`).join('')}</select></label>
   </div>
   <div class="bookList">${tags.map(tag=>`<section class="bookGroup" data-book-group="g:${esc(tag)}">
     <h3 class="bookHeading"><span>${esc(groupName(tag))}</span><small data-group-count>${groups.get(tag).length} 台</small></h3>
     ${groups.get(tag).map(d=>{
      const key=[d.alias,d.tag,addressFor(d),d.target.device_id||''].join(' ').toLowerCase();
      return `<article class="bookRow row" data-book-filter="${esc(key)}">
        <span class="square">${i(d.target.kind==='lan'?'pc':'relay')}</span>
        <div class="grow"><b>${esc(d.alias)}</b><small>${esc(addressFor(d))}</small></div>
        <div class="buttons">${d.target.kind==='lan'?btn('bookWakeOpen','唤醒','','white tiny',d.id,!canWake(d)):''}${btn('bookUse','使用','link','primary tiny',d.id,!!m.link.phase)}${btn('bookEdit','编辑','edit','white tiny',d.id,edit)}${btn('bookDelete','移除','','white tiny',d.id,edit)}</div>
      </article>`
    }).join('')}</section>`).join('')||'<div class="bookEmpty">还没有收藏。也可从「附近的设备」直接收藏。</div>'}</div>
   <div id="bookNoMatch" class="bookEmpty" role="status" hidden>当前分组没有符合搜索的设备。</div>
 </section>`
}
function filterBook(){
 const query=$('bookSearch');
 if(!query)return;
 if(query.value!==bookSearch)query.value=bookSearch;
 const picker=$('bookGroup');
 if(!Array.from(picker.options).some(o=>o.value===bookGroup))bookGroup='';
 if(picker.value!==bookGroup)picker.value=bookGroup;
 const q=bookSearch.trim().toLowerCase();
 let total=0;
 for(const group of document.querySelectorAll('[data-book-group]')){
   const included=!bookGroup||group.dataset.bookGroup===bookGroup;
   let count=0;
   for(const row of group.querySelectorAll('[data-book-filter]')){
     row.hidden=!included||!row.dataset.bookFilter.includes(q);
     if(!row.hidden)count++
   }
   group.hidden=count===0;
   group.querySelector('[data-group-count]').textContent=count+' 台';
   total+=count
 }
 $('bookNoMatch').hidden=total!==0||!m.book?.entries?.length
}
function guide(){
 const lesson=(n,ic,title,steps,action='')=>`<section class="sheet lesson"><div class="row"><span class="square">${i(ic)}</span><h3>${title}</h3><small>0${n}</small></div><ol>${steps.map(step=>`<li>${step}</li>`).join('')}</ol>${action}</section>`;
 return `<div class="lessons">
 ${lesson(1,'wifi','直连',[
   '支持 Tailscale、ZeroTier 与局域网 IP（端口 47830）。',
   '接收方确认一次后，本次连接拥有全部权限。也可使用对方设置的密码直连。'
 ],btn('files','去连接','arrow','text'))}
 ${lesson(2,'send','文件与聊天',[
   '拖入文件点发送；加密连接支持共享清单取件。',
   '配对后可用会话聊天发送单行消息。'
 ],btn('files','文件互传','arrow','text'))}
 ${lesson(3,'clip','剪贴板',[
   '授权连接后，任一端可开启剪贴板共享；共享关闭后可再次手动开启。'
 ],`<div class="lessonFoot"><small>${esc(clipLabel())}</small>${clipToggle()}</div>`)}
 ${lesson(4,'remote','远程桌面与键鼠',[
   '密码连接后可直接远控、跨屏和切换显示器。按 Esc 停止。'
 ],btn('remote','远程桌面','arrow','text'))}
 ${lesson(5,'relay','自建中继',[
   '跨网无法直连时使用中继地址、密钥与 9 位设备 ID。'
 ],btn('relay','自建中继','relay','text',0,!!m.link.phase))}
 </div>`
}
function widget(){
 const l=m.link,k=m.sharing,changes=[];
 if(l.phase==='accountCheck')changes.push('验证同账号…');
 if(l.phase==='awaitApproval')changes.push('等待对方授权');
 if(l.phase==='approve')changes.push('收到连接请求');
 if(l.phase==='verify')changes.push(l.confirmed?'等待对方核对':'待核对验证码');
 if(k?.phase==='offer')changes.push(k.side==='view'?'远程桌面请求':'键鼠请求');
 if(m.incoming?.phase==='wait')changes.push('待接收文件');
 if(m.link.extra?.pick)changes.push('待确认取件');
 if(m.clip?.remote&&!m.clip?.local)changes.push('对方已开启剪贴板');
 const active=k&&k.phase!=='offer';
 const jobs=[['发送',m.outgoing],['接收',m.incoming]].filter(([,j])=>j);
 const info=jobs.map(([label,j])=>label+(j.phase==='wait'?'待确认':' '+Math.floor(100*j.done/Math.max(1,j.total))+'%')).join(' · ');
 const temporary=!!m.unattended_seconds;
 const status=active?shareTitle(k):temporary?'临时无人值守已开启':(changes.join(' · ')||info||(m.packing?'正在打包文件夹':ready()?(l.encrypted?'已连接 · 文件加密':'已连接 · 文件未加密'):l.phase?'正在建立连接':m.config.visible?'等待连接 · 局域网可见':'未连接 · 已隐藏'));
 const details=[active?changes.join(' · '):'',active||changes.length?info:'',m.clip?.enabled?'剪贴板共享中':m.clip?.local?'剪贴板待对方开启':'',m.note?.[1]].filter(Boolean);
 return `<div class="widgetTop"><span class="square">${i(l.mobile?'phone':'link')}</span>${text(l.peer||'连屿 · '+m.config.name,'grow')}${btn('restore','展开','restore','text tiny')}${btn('exit','退出','','text tiny')}</div>
 <div class="row widgetBody ${temporary?'controlOn broadcasting':active?(k.side==='view'&&k.phase==='receiving'?'controlOn broadcasting':'controlOn'):''}"><button data-op="restore" class="grow" title="展开主窗口">${text(status)}<small>${text(temporary?'授权剩余约 '+Math.ceil(m.unattended_seconds/60)+' 分钟':(details.join(' · ')||(ready()?'点此展开主窗口':m.nics[0]?.ip||'展开主窗口')))}</small></button>${temporary?btn('unattendedOff','撤销','stop','danger tiny'):active?btn('stop','停止','stop','danger tiny',k.id):changes.length?btn('restore','查看','arrow','primary tiny'):''}</div>`
}
function connectionFailure(){
 if(!m.last_error||m.link.phase)return '';
 return `<section class="failure" role="status">
    <div class="space"><b>上次连接未成功</b>${btn('clearError','','close','icon')}</div>
    <p class="selectable">${esc(m.last_error)}</p>
    <div class="buttons">${btn('repair','连接修复','tools','white tiny')}${btn('reverse','从对端发起','back','text')}${btn('relay','自建中继','relay','text')}</div></section>`
}
function render(){
 if(!m)return;
 if(gridDrag&&(tab!=='keys'||m.mini||m.sharing))finishGridDrag();
 if(canvasPan&&(tab!=='keys'||m.mini))canvasPan=null;
 if(m.mini){put('widget',widget());return}
 put('widget','');
 let nav=k=>btn(k,titles[k],k,tab===k?'on':'');
 put('nav',navigation.map(nav).join(''));
 $('nav').style.setProperty('--nav-index',navigation.indexOf(tab));
 $('nav').classList.toggle('hasSelection',!!$('nav').querySelector('.on'));
 put('sideSettings',btn('appearance','主题与动效','palette',tab==='settings'&&section==='look'?'on':'')+btn('settings','设置','settings',tab==='settings'&&section!=='look'?'on':''));
 put('deviceId',tab!=='connectPage'&&m.device_id?`<div class="myId"><span class="space">本机 ID ${btn('copyId','复制 ID','copy','icon labelOff')}</span><span id="myId" class="selectable">${esc(spaced(m.device_id))}</span></div>`:'');
 put('self',`<button data-op="settings"><span class="square">${i('pc')}</span><div class="grow">${text(m.config.name)}<small class="selectable">${esc(m.nics[0]?.ip||'本机')}</small></div></button>`);
 const helper=tab==='guide'?btn('back','返回','back','text'):'';
 const toolbar=tab==='keys'?(ready()?btn('quit','断开','link','white'):btn('connect','连接设备','link','white',0,!!m.link.phase)):(tab==='connectPage'?btn('manualMd','手册','guide','text'):'');
 put('header',`<h1>${titles[tab]}</h1><div class="buttons">${toolbar}${helper}</div>`);
 const warn=m.listen_error||m.discovery_error;
 const k=m.sharing;
 const broadcasting=k?.side==='view'&&k.phase==='receiving';
 const audio=m.link.extra?.view||{};
 const audioSwitch=broadcasting&&m.link.extra?.caps?.audio?btn('audioHost',audio.audio_allowed?'停止声音':audio.audio_requested?'允许共享声音':'共享声音','','white tiny',k.id):'';
 const bar=k&&k.phase!=='offer'&&!live(k)?`<div class="activebar space ${broadcasting?'broadcasting':''}"><span>${i(k.side==='view'?'remote':'keys')}　${shareTitle(k)}${broadcasting?' · '+esc(m.link.peer):''}${k.phase==='receiving'?' · Esc 停止':''}</span><div class="buttons">${audioSwitch}${btn('stop','停止','stop','white tiny',k.id)}</div></div>`:'';
 const lease=m.unattended_seconds?`<div class="activebar space broadcasting"><span>${i('lock')}　临时无人值守 · ${esc(m.link.peer)} · 剩余约 ${Math.ceil(m.unattended_seconds/60)} 分钟</span>${btn('unattendedOff','立即撤销','stop','white tiny')}</div>`:'';
 put('control',bar+lease);
 put('hero',tab==='keys'?'':(warn?`<div class="alert">${esc(warn)}</div>`:'')+connectionFailure());
 const activeEl=document.activeElement;
 const keepFocus=activeEl&&['chatInput','directText','bookSearch','bookGroup','connectAddress','connectPassword'].includes(activeEl.id)?{id:activeEl.id,start:activeEl.selectionStart,end:activeEl.selectionEnd,dir:activeEl.selectionDirection}:null;
 const prevChat=$('page').querySelector('.chatList');
 const prevChatTop=prevChat?prevChat.scrollTop:null;
 const prevShelf=$('page').querySelector('.shelfList');
 const prevShelfTop=prevShelf?prevShelf.scrollTop:null;
 const keepViewer=tab==='remote'&&live(k)&&$('viewer')?.dataset.session===`${m.sid}-${k.id}`;
 if(tab==='keys'&&(gridDrag||canvasPan)){
   // Keep pointer capture while LAN beacons update the model.
 }else if(keepViewer){
   syncViewerControls(k);
 }else{
   put('page',({connectPage,files:filePage,keys:keyPage,remote:remotePage,book:bookPage,history:historyPage,settings,guide})[tab]());
   if(tab==='remote'&&live(k))bindViewer();
 }
 if(tab==='book')filterBook();
 if(tab==='files'){paintProgress('sendMeter',m.outgoing);paintProgress('receiveMeter',m.incoming)}
 const chatInput=$('chatInput');
 if(chatInput&&chatInput.value!==chatDraft)chatInput.value=chatDraft;
 const directInput=$('directText');
 if(directInput&&directInput.value!==directDraft)directInput.value=directDraft;
 const chatList=$('page').querySelector('.chatList');
 if(chatList){
   const msgs=m.link.extra?.messages||[];
   const sig=`${m.sid}:${msgs.length}:${msgs.at(-1)?.mine??''}:${msgs.at(-1)?.text??''}`;
   if(sig!==lastChatSig||prevChatTop===null){chatList.scrollTop=chatList.scrollHeight;lastChatSig=sig}
   else chatList.scrollTop=prevChatTop;
 }
 const shelfList=$('page').querySelector('.shelfList');
 if(shelfList&&prevShelfTop)shelfList.scrollTop=prevShelfTop;
 modal();
 if(keepFocus&&!dialogKey){
   const el=$(keepFocus.id);
   if(el&&document.activeElement!==el){
     el.focus({preventScroll:true});
     if(keepFocus.start!=null&&keepFocus.end!=null){try{el.setSelectionRange(keepFocus.start,keepFocus.end,keepFocus.dir||'none')}catch{}}
   }
 }
}
function modal(){
 const l=m.link,r=m.incoming,s=m.sharing;
 let title='',body='',actions='',key='',close=true;
 if(l.phase==='approve'){
   close=false;title='允许连接？';key='approve'+m.sid+l.confirmed;
   body=`<p><b>${esc(l.peer)}</b> · ${esc(l.addr)}</p><div class="code">${esc(l.code)}</div><p>仅同意你认识的设备。允许后可互相远控和传文件，剪贴板也会默认开启；断开即失效。</p>`;
   actions=btn('quit','拒绝')+btn('confirm',l.confirmed?'正在连接…':'允许本次连接','check','primary',0,l.confirmed)
 }else if(l.phase==='verify'){
   close=false;title='核对验证码';key='verify'+m.sid+l.confirmed;
   body=`<p>${esc(l.peer)} · ${esc(l.addr)}</p><div class="code">${esc(l.code)}</div>`;
   actions=btn('quit','断开')+btn('confirm',l.confirmed?'等待对方':'确认','check','primary',0,l.confirmed)
 }else if(l.phase==='dial'&&l.invite&&l.room){
   close=false;key='invitation'+m.sid;title='等待连接';
   body=`<div class="inviteInfo">
    <div class="space"><span>本机 ID</span><b id="inviteId" class="selectable">${esc(spaced(l.room))}</b>${btn('copyId','复制 ID','copy','icon labelOff')}</div>
    <div class="space"><span>临时密码</span><b id="invitePin" class="selectable">${esc(l.invite)}</b>${btn('copyPin','复制密码','copy','icon labelOff')}</div>
   </div>`;
   actions=btn('quit','取消','','white')
 }else if(s?.phase==='offer'&&s.side==='view'){
   const reqScreen=m.link.extra?.view?.requested||'';
   close=false;
   title=reqScreen?'切换屏幕？':'允许远控？';
   key='viewPermit'+m.sid+'-'+s.id+'-'+(reqScreen||screenLabel());
   body=`<p><b>${esc(l.peer)}</b> · ${esc(reqScreen||screenLabel())}</p>`;
   actions=btn('deny','拒绝','','white',s.id)+btn('permit','允许','remote','primary',s.id,reqScreen?false:(!!m.screen_selection&&!selectedScreen()))
 }else if(s?.phase==='offer'){
   close=false;title='允许键鼠控制？';key='permit'+m.sid+'-'+s.id;
   body=`<p>${esc(l.peer)} · ${esc(s.side)}</p>`;
   actions=btn('deny','拒绝','','white',s.id)+btn('permit','允许','','primary',s.id)
 }else if(r?.phase==='wait'){
   close=false;title='接收 '+r.items.length+' 项文件？';key='reply'+m.sid+'-'+r.id;
   body=`<p>${esc(l.peer)} · ${sizes(r.total)}</p>${items(r.items)}`;
   actions=btn('decline','拒绝','','white',r.id)+btn('reply','接收','recv','primary',r.id)
 }else if(l.extra?.pick){
   const pick=l.extra.pick,item=m.queue?.[pick.slot];
   const label=item?item.name+' · '+sizes(item.size):'#'+pick.slot;
   close=false;title='发送取件？';key='pick'+m.sid+'-'+pick.id+'-'+pick.slot;
   body=`<p><b>${esc(l.peer)}</b> · ${esc(label)}</p>`;
   actions=btn('denyFetch','拒绝','','white',pick.id)+btn('allowFetch','发送','send','primary',pick.id)
 }else if(panel===('audioConsent:'+m.sid+':'+s?.id)&&s?.side==='view'&&s.phase==='receiving'&&l.extra?.caps?.audio&&!l.extra.view.audio_allowed){
   title='共享此电脑的声音？';key='audioConsent'+m.sid+'-'+s.id;
   body='<p>对方会听到此电脑播放的声音。不采集麦克风。</p>';
   actions=btn('close','取消')+btn('audioAllow','共享声音','','primary',s.id)
 }else if(panel==='hostPassword'&&!l.phase){
   title='本机连接密码';key='hostPassword';
   body=`<label>连接密码<input id="hostPassword" maxlength="64" value="${esc(m.config.password||'')}" placeholder="留空使用手动授权" autocomplete="off" spellcheck="false"></label><p>密码通过后自动拥有远控、文件与剪贴板权限。</p>`;
   actions=btn('close','取消')+btn('savePassword','保存','check','primary')
 }else if(panel==='bookEdit'&&bookDraft&&!m.sharing&&!m.book?.error){
   const d=bookDraft,t=d.target,relay=t.kind==='relay';
   title=d.id?'编辑收藏':'新建收藏';key='bookEdit'+d.id;
   body=`<label>设备别名<input id="bookAlias" maxlength="32" value="${esc(d.alias||'')}" autocomplete="off"></label>
    <label>标签（可选）<input id="bookTag" maxlength="24" value="${esc(d.tag||'')}" autocomplete="off" placeholder="例如 家里 / 办公室"></label>
    <label>地址类型<select id="bookKind"><option value="lan" ${relay?'':'selected'}>局域网／虚拟网 IPv4</option><option value="relay" ${relay?'selected':''}>中继地址与设备 ID</option></select></label>
    <div id="bookLan" ${relay?'hidden':''}><label>目标 IPv4<input id="bookIp" value="${esc(t.ip||'')}" maxlength="15" placeholder="192.168.1.23" autocomplete="off"></label></div>
    <div id="bookRelay" ${relay?'':'hidden'}><label>中继地址<input id="bookServer" value="${esc(t.server||'')}" maxlength="255" placeholder="relay.example.com:47831" autocomplete="off"></label>
      <label>对方设备 ID<input id="bookRoom" inputmode="numeric" value="${esc(t.device_id||'')}" maxlength="11" placeholder="9 位数字" autocomplete="off"></label></div>
    <small>仅本机保存。不保存实例密钥、临时密码或账号凭据。</small>`;
   actions=btn('close','取消')+btn('bookSave','保存收藏','check','primary')
 }else if(panel==='bookWake'&&bookDraft&&canWake(getBook(bookDraft.id))){
   title='局域网唤醒';key='bookWake'+bookDraft.id;
   body=`<p>向与本机同网段的「${esc(bookDraft.alias)}」（${esc(bookDraft.target.ip)}）发送单次唤醒包。</p>
   <p>需事先在目标网卡和固件开启 Wake-on-LAN。请填写你获准管理的设备的网卡 MAC；不会保存 MAC，不会自动连接或登录。</p>
   <label>目标网卡 MAC<input id="wakeMac" maxlength="17" autocomplete="off" spellcheck="false" placeholder="02:11:22:33:44:55"></label>`;
   actions=btn('close','取消')+btn('bookWake','发送唤醒包','','primary',bookDraft.id)
 }else if(panel==='bookDelete'&&bookDraft&&!m.sharing&&!m.book?.error){
   title='移除设备收藏？';key='bookDelete'+bookDraft.id;
   body=`<p>从本机设备簿移除「${esc(bookDraft.alias)}」。不会删除设备上的任何文件。</p>`;
   actions=btn('close','取消')+btn('bookRemove','移除收藏','','danger')
 }else if(panel==='clipboard'&&ready()){
   title='开启本次剪贴板共享？';key='clipboard'+m.sid;
   body=`<p>仅与 <b>${esc(l.peer)}</b> 共享，双方都开启才会生效，断开即关闭。</p>
   <p>${l.mobile?'电脑新复制的文字将发送至手机。手机需要手动发送或复制文字。文件请单独传输。':'此后新复制的文字与普通文件会自动发送并接收，部分文件需单独确认。每批文件最多 1 GiB，文件夹请用普通发送。'}</p>
   <div class="alert">剪贴板内容会被替换。请先关闭共享，再复制密码、验证码或敏感资料。${!l.encrypted&&!l.mobile?'当前文件内容未加密。':''}</div>`;
   actions=btn('close','取消')+btn('allowClip','仅本次开启','clip','primary')
 }else if(panel==='unattendedAsk'&&ready()&&l.encrypted&&!s&&!m.unattended_seconds){
   title='确认开启临时无人值守？';key='unattended-'+m.sid;
   body=`<div class="alert"><b>${esc(l.peer)}</b> 可以在这条已核验的加密连接上免确认查看并控制「${esc(screenLabel())}」一次，最长 15 分钟。</div>
     <p>请先关闭敏感应用。停止、锁屏、断开或超时将撤销；不支持锁屏、UAC 安全桌面与开机常驻。</p>`;
   actions=btn('close','取消','','white')+btn('unattendedOn','允许本次会话','lock','danger')
 }else if(panel==='accountOpen'&&!l.phase&&!m.account?.busy&&!m.account?.user){
   title='登录自建账号';key='account';
   body=`<p>请核实服务器地址。密码和登录会话不会写入配置。登录不会授予设备权限。</p>
     <label>HTTPS 账号服务器<input id="accountServer" type="url" maxlength="255" placeholder="https://account.example.com" autocomplete="off" spellcheck="false"></label>
     <label>用户名<input id="accountUser" value="admin" maxlength="64" autocomplete="off" spellcheck="false"></label>
     <label>密码<input id="accountPassword" type="password" maxlength="256" autocomplete="off" spellcheck="false"></label>`;
   actions=btn('close','取消','','white')+btn('accountLogin','登录','link','primary')
 }else if(panel==='udpOpen'&&!l.phase){
   title='配置 UDP 直连尝试';key='udp';
   body=`<p>双方都须显式配置 STUN 并使用加密中继配对，核对后才尝试 UDP。仅使用你获准使用的 STUN 服务；服务器会看到公网地址。不更改防火墙配置。</p>
    <label>STUN 公网 IPv4:端口<input id="udpStun" maxlength="21" value="${esc(m.udp_stun||'')}" placeholder="公网 IPv4:3478" autocomplete="off" spellcheck="false"></label><small>只在本次运行生效。请勿使用陌生服务。</small>`;
   actions=btn('close','取消')+btn('udpSet','启用尝试','wifi','primary')
 }else if(panel==='repair'&&!l.phase){
   const networks=m.net_candidates||[];
   title='连接修复';key=JSON.stringify(['repair',m.sid,m.net_busy,m.net_report,m.nics,networks,m.listen_error,m.discovery_error,m.config.visible]);
   body=`<p><b>快速修复</b>只刷新网卡、监听和广播；上次用 IP 连失败时会重试一次。<b>详细检测</b>可查看端口占用；需要修改入站规则时再点<b>修复防火墙</b>。</p>${networkSummary()}
     ${networks.length?`<div class="fixbox trustNetwork"><b>公用网络</b><label>选择网络<select id="repairNetwork">${networks.map(n=>`<option value="${n.index}">${esc(n.name+' · '+n.alias+' · '+n.addresses.join(', '))}</option>`).join('')}</select></label>
      ${btn('trustNetworkOpen','设为专用并修复','wifi','white',0,m.net_busy||!m.config.visible)}</div>`:''}`;
   actions=btn('undoRepair','撤销规则','','text',0,m.net_busy)+btn('applyRepair','修复防火墙','lock','white',0,m.net_busy)+btn('repairRun','快速修复','wifi','primary',0,m.net_busy)
 }else if(panel==='trustNetwork'&&networkTarget&&!l.phase&&!m.net_busy){
   title='设为专用网络？';key='trustNetwork'+networkTarget.fingerprint;
   body=`<p><b>${esc(networkTarget.name)}</b> · ${esc(networkTarget.alias)}<br>${esc(networkTarget.addresses.join(', '))}</p>`;
   actions=btn('repairBack','返回','','white')+btn('trustNetwork','确认并修复','wifi','riskButton')
 }else if(panel==='usbPhone'&&!l.phase){
   title='USB 控制手机';key='usbPhone';
   body=`<p>选择解压后的 <span class="selectable">scrcpy.exe</span></p><p class="selectable">https://github.com/Genymobile/scrcpy/releases</p>`;
   actions=btn('close','取消')+btn('usbLaunch','选择 scrcpy','phone','primary')
 }else if(['manual','relay','legacy'].includes(panel)&&!l.phase){
   title=panel==='manual'?'手动连接':'自建中继';key=panel;
   body=`<div class="switch">${btn('manual','IP 直连','',panel==='manual'?'on':'')}${btn('relay','ID 连接','',panel==='relay'?'on':'')}${btn('legacy','兼容模式','',panel==='legacy'?'on':'')}</div>`;
   if(panel==='manual'){
    body+=`<label>目标 IP<input id="ip" value="${esc(bookPreset?.ip||'')}" placeholder="Tailscale / ZeroTier / 局域网 IP" maxlength="21" autocomplete="off" spellcheck="false"></label><label>连接密码<input id="dialPass" value="${esc(dialPassword)}" placeholder="留空由对方确认" maxlength="64" autocomplete="off" spellcheck="false"></label>${nicChips()}`;
    actions=btn('dial','连接','link','primary')
   }else{
    body+=`<label>中继地址<input id="server" value="${esc(bookPreset?.server||'')}" placeholder="relay.example.com:47831" maxlength="255" autocomplete="off" spellcheck="false"></label><label>实例密钥<input id="secret" type="password" placeholder="32 位十六进制密钥" maxlength="32" autocomplete="off" spellcheck="false"></label>`;
    if(panel==='relay'){
      body+=`<div class="inviteInfo">
        <p>本机 ID　<b class="selectable">${esc(spaced(m.device_id))}</b></p>
        <p>填好服务器和密钥，选「等待邀请」可生成本次临时密码。若对方已在等待，请填写下方信息。</p>
      </div>
      <div class="inviteInputs"><label>对方设备 ID<input id="room" value="${esc(bookPreset?.device_id||'')}" inputmode="numeric" placeholder="9 位数字" maxlength="11" autocomplete="off"></label>
      <label>对方临时密码<input id="pin" inputmode="numeric" type="password" placeholder="8 位数字" maxlength="8" autocomplete="off"></label></div>
      <small>需中继 0.2.0 或更新版本。实例密钥和临时密码不会保存。</small>`;
      actions=btn('waitInvite','等待邀请')+btn('dialInvite','按 ID 连接','link','primary')
    }else{
      body+='<p>兼容 0.1.0 中继。两端填同一服务器和实例密钥，一端等待，另一端发起。不使用设备 ID 和临时密码，接收方确认一次后建立全权限会话。</p>';
      actions=btn('waitRelay','等待连接')+btn('dialRelay','发起连接','link','primary')
    }
    body+=relayHelp()
   }
 }else if(panel==='near'){
   title='附近的设备';key=panel+JSON.stringify(m.peers);
   body=`<div class="list">${m.peers.map(p=>`<div class="row"><div class="grow"><b>${text(p.name)}</b><small>${esc(p.route+' · '+p.ip)}</small></div>${btn('bookFavorite','收藏','','white tiny',p.ip,!!m.book?.error||!!m.sharing)}${btn('direct','连接','','primary tiny',p.ip)}</div>`).join('')||'<p>暂无设备，可以尝试手动连接</p>'}</div>`;
   actions=btn('manual','手动连接','plus','white')
 }else if(panel==='rename'){
   title='修改设备名称';key=panel;
   body=`<label>在附近电脑上显示的名称<input id="name" maxlength="24" value="${esc(m.config.name)}"></label>`;
   actions=btn('saveName','保存','check','primary')
 }else if(panel.startsWith('detail:')){
   const h=m.history[Number(panel.slice(7))];
   if(h){key=panel+h.when;title=h.sent?'发送详情':'接收详情';if(!h.sent&&h.result==='完成')actions=btn('open','打开当前接收目录','folder','white');body=`<p>${esc(h.peer)} · ${esc(h.result)}</p>${items(h.items)}`}
 }
 const broadcasting=key&&(s?.side==='view'&&s.phase==='receiving'||m.unattended_seconds>0);
 if(broadcasting)key+='-sharing-'+(s?.id||0);
 if(dialogKey===key)return;
 dialogKey=key;
 put('modal',key?`<div class="dialog" role="dialog" aria-modal="true">${broadcasting?$('control').innerHTML:''}<div class="space"><h2>${title}</h2>${close?btn('close','','close','icon'):''}</div>${body}<div class="buttons">${actions}</div></div>`:'');
 document.querySelector('main').inert=!!key;document.querySelector('aside').inert=!!key;
 if(key)($('modal').querySelector('input')||$('modal').querySelector('button'))?.focus()
}
function act(op,id){
 if(op==='settings')section='general';
 if(op==='appearance'){section='look';return go('settings')}
 if(Object.hasOwn(titles,op))return go(op);
 switch(op){
  case 'section':
   if(tab==='settings'&&Object.hasOwn(sections,id)&&section!==id){section=id;window.scrollTo(0,0);render();enterPage()}
   return;
  case 'theme':
   if(!Object.hasOwn(themes,id)||theme===id)return;
   theme=id;applyLook();savePreference('theme',theme);render();
   {const swatch=document.querySelector('.swatch[aria-pressed=true]');
    swatch?.focus({preventScroll:true});
    animateOnce(swatch?.querySelector('.swatchName>.ic'),[
     {scale:.58,opacity:.35},{scale:1.18,opacity:1,offset:.63},{scale:1,opacity:1}
    ],{duration:285,easing:'ease-out'})}
   return;
  case 'motion':
   {
     motion=!motion;applyLook();savePreference('motion',motion?'yes':'no');render();
     document.querySelector('[data-op=motion]')?.focus({preventScroll:true});
     if(motion)enterPage()
   }return;
  // While a dialog is open the sidebar is inert and its text cannot be selected.
  case 'copyId':return copyText($('inviteId')?'inviteId':'myId');
  case 'copyPin':return copyText('invitePin');
  case 'copyAddr':return copyValue(id);
  case 'hostPassword':if(!m.link.phase)panel='hostPassword';break;
  case 'savePassword':send('setPassword',{value:$('hostPassword')?.value??''});panel='';break;
  case 'bookAdd':case 'bookEdit':case 'bookFavorite':{
    if(m.sharing||m.book?.error)return;
    if(op==='bookEdit'){
      bookDraft=getBook(id);
      if(!bookDraft)return;
    }else{
      const peer=op==='bookFavorite'?m.peers.find(p=>p.ip===id):null;
      if(op==='bookFavorite'&&(!peer||panel!=='near'))return;
      bookDraft={id:0,alias:peer?.name||'',tag:'',target:{kind:'lan',ip:peer?.ip||''}};
    }
    panel='bookEdit';break
  }
  case 'bookSave':{
    if(panel!=='bookEdit'||!bookDraft||m.sharing||m.book?.error)return;
    const alias=$('bookAlias').value.trim(),tag=$('bookTag').value.trim(),kind=$('bookKind').value;
    const ip=$('bookIp').value.trim(),server=$('bookServer').value.trim(),device_id=$('bookRoom').value.replace(/\s/g,'');
    if(!alias){toast('请输入设备别名');$('bookAlias').focus();return}
    if(kind==='lan'&&(!/^\d{1,3}(\.\d{1,3}){3}$/.test(ip)||ip.split('.').some(n=>+n>255))){
      toast('请输入有效的 IPv4 地址');$('bookIp').focus();return
    }
    if(kind==='relay'&&(!server.includes(':')||! /^[1-9]\d{8}$/.test(device_id)||device_id===m.device_id)){
      toast('请输入中继地址及对方的 9 位设备 ID');$('bookServer').focus();return
    }
    if(kind!=='lan'&&kind!=='relay')return;
    send('bookSave',{id:bookDraft.id,value:JSON.stringify({alias,tag,target:kind==='lan'?{kind,ip}:{kind,server,device_id}})});
    bookDraft=null;panel='';break
  }
  case 'bookReload':if(!m.sharing)send(op);return;
  case 'bookDelete':
    if(!m.sharing&&!m.book?.error&&(bookDraft=getBook(id)))panel='bookDelete';
    break;
  case 'bookRemove':
    if(panel==='bookDelete'&&bookDraft&&!m.sharing&&!m.book?.error)send(op,{id:bookDraft.id});
    bookDraft=null;panel='';break;
  case 'bookUse':{
    const d=getBook(id);
    if(m.link.phase||!d)return;
    bookPreset=d.target;
    panel=d.target.kind==='lan'?'manual':'relay';break
  }
  case 'bookWakeOpen':{
    const d=getBook(id);
    if(!canWake(d))return;
    bookDraft=d;panel='bookWake';break
  }
  case 'bookWake':{
    const d=getBook(id);
    if(panel!=='bookWake'||bookDraft?.id!==d?.id||bookDraft?.target.ip!==d?.target.ip||!canWake(d))return;
    const input=$('wakeMac');
    const value=input.value.trim();
    if(!/^(?:[0-9a-f]{12}|[0-9a-f]{2}([:-])(?:[0-9a-f]{2}\1){4}[0-9a-f]{2})$/i.test(value)){
      toast('请输入目标网卡的 MAC 地址');input.focus();return
    }
    send('bookWake',{id:d.id,value});input.value='';bookDraft=null;panel='';break
  }
  case 'accountOpen':if(!m.link.phase&&!m.account?.user&&!m.account?.busy)panel='accountOpen';break;
  case 'accountLogin':{
    if(panel!=='accountOpen'||m.link.phase)return;
    const value=$('accountServer').value.trim(),extra=$('accountUser').value.trim(),secret=$('accountPassword');
    if(!value.startsWith('https://')||!extra||!secret.value){toast('请填写 HTTPS 地址、用户名和密码');return}
    send('accountLogin',{value,extra,pin:secret.value});secret.value='';panel='';break
  }
  case 'accountRefresh':case 'accountLogout':if(m.account?.user&&!m.account.busy)send(op);return;
  case 'udpOpen':if(!m.link.phase)panel='udpOpen';break;
  case 'udpSet':{
    if(panel!=='udpOpen'||m.link.phase)return;
    const value=$('udpStun').value.trim();
    if(!/^\d{1,3}(\.\d{1,3}){3}:\d{1,5}$/.test(value)){toast('请填写公网 IPv4:端口');return}
    send('udpStun',{value});panel='';break
  }
  case 'udpOff':if(!m.link.phase)send('udpStun',{value:''});return;
  case 'rtcToggle':
   if(!m.link.phase&&typeof m.rtc_enabled==='boolean'){
     send('rtcToggle',{ok:!m.rtc_enabled});
   }return;
  case 'unattendedAsk':if(ready()&&m.link.encrypted&&!m.sharing)panel='unattendedAsk';break;
  case 'unattendedOn':
    if(panel==='unattendedAsk'&&ready()&&m.link.encrypted&&!m.sharing){send('unattended',{ok:true})}
    panel='';break;
  case 'unattendedOff':send('unattended',{ok:false});panel='';break;
  case 'manualMd':send('manualMd');return;
  case 'back':return go(beforeGuide);
  case 'toggleClip':if(ready()){if(m.clip?.local)send('clip',{ok:false});else if(m.link.trusted)send('clip',{ok:true});else panel='clipboard'}break;
  case 'allowClip':if(panel==='clipboard'&&ready())send('clip',{ok:true});panel='';break;
  case 'close':panel='';bookDraft=bookPreset=null;break;
  case 'manual':case 'near':case 'relay':case 'legacy':case 'rename':bookPreset=null;panel=op;break;
  case 'repairDirect':
    bookPreset=networkTarget=null;panel='repair';
    if(!m.link.phase&&!m.net_busy)send('repairConnect',m.last_error&&lastDirect?lastDirect:{});
    break;
  case 'repair':
    bookPreset=networkTarget=null;panel='repair';break;
  case 'repairRun':if(!m.link.phase&&!m.net_busy&&panel==='repair')send('repairConnect',m.last_error&&lastDirect?lastDirect:{});break;
  case 'repairBack':networkTarget=null;panel='repair';break;
  case 'trustNetworkOpen':{
    if(panel!=='repair'||m.link.phase||m.net_busy||!m.config.visible)return;
    const selected=Number($('repairNetwork')?.value);
    networkTarget=m.net_candidates?.find(n=>n.index===selected);
    if(networkTarget)panel='trustNetwork';
    break
  }
  case 'trustNetwork':
    if(panel==='trustNetwork'&&networkTarget&&!m.link.phase&&!m.net_busy&&m.config.visible)
      send('trustNetwork',{id:networkTarget.index,value:networkTarget.fingerprint});
    networkTarget=null;panel='repair';break;
  case 'usbPhone':if(!m.link.phase)panel='usbPhone';break;
  case 'usbLaunch':if(panel==='usbPhone'&&!m.link.phase){panel='';send('usbPhone')}break;
  case 'reverse':bookPreset=null;panel='manual';break;
  case 'diagnose':if(!m.link.phase&&!m.net_busy)send('diagnose');return;
  case 'clearError':send('clearError');return;
  case 'dialInvite':case 'waitInvite':{
    if(panel!=='relay'||m.link.phase)return;
    const ok=op==='dialInvite',value=$('server').value.trim(),extra=$('secret').value.trim();
    const room=ok?$('room').value.replace(/\s/g,''):'',pin=ok?$('pin').value.trim():'';
    if(!value.includes(':')){toast('请输入中继地址和端口');$('server').focus();return}
    if(!/^[0-9a-fA-F]{32}$/.test(extra)){toast('请填写 32 位十六进制实例密钥');$('secret').focus();return}
    if(ok&&(!/^\d{9}$/.test(room)||room===m.device_id)){toast('请填写对方的 9 位设备 ID');$('room').focus();return}
    if(ok&&!/^\d{8}$/.test(pin)){toast('请填写对方的 8 位临时密码');$('pin').focus();return}
    send('invite',{ok,value,extra,room,pin});$('pin').value=$('secret').value='';break
  }
  case 'applyRepair':case 'undoRepair':
    if(!m.link.phase&&!m.net_busy&&panel==='repair')send('firewall',{ok:op==='applyRepair'});
    return;
  case 'detail':panel='detail:'+id;break;
  case 'connect':bookPreset=null;panel=m.peers.length?'near':'manual';break;
  case 'direct':lastDirect={value:id,pin:dialPassword};send('dial',lastDirect);break;
  case 'dial':{
    const value=$('ip').value.trim(),pin=$('dialPass')?.value??'';
    dialPassword=pin;savePreference('dialPassword',pin);
    lastDirect={value,pin};send('dial',lastDirect);break
  }
  case 'dialRelay':case 'waitRelay':send('relay',{value:$('server').value,extra:$('secret').value,ok:op==='dialRelay'});break;
  case 'saveName':send('rename',{value:$('name').value});panel='';break;
  case 'show':case 'hide':send('visible',{ok:op==='show'});break;
  case 'updateCheck':case 'updateInstall':send(op);break;
  case 'autostart':send('autostart',{ok:!m.autostart});break;
  case 'audioHost':case 'audioAllow':{
   const k=m?.sharing,extra=m?.link.extra;
   if(!extra?.caps?.audio||k?.side!=='view'||k.phase!=='receiving'||k.id!==Number(id))return;
   if(op==='audioAllow'){
     if(panel!==('audioConsent:'+m.sid+':'+k.id)||extra.view.audio_allowed)return;
     send('audioConsent',{id:k.id,ok:true});panel='';
   }else if(extra.view.audio_allowed){send('audioConsent',{id:k.id,ok:false})}
   else panel='audioConsent:'+m.sid+':'+k.id;
   break
  }
  case 'audioPlayback':{
   const k=m?.sharing,extra=m?.link.extra;
   if(tab==='remote'&&!leaving&&!m.mini&&!dialogKey&&live(k)&&k.side==='view'&&extra?.caps?.audio){
     send('audioPlayback',{id:k.id,ok:!extra.view.audio_requested});
   }
   return
  }
  case 'viewRequest':if(ready()&&!m.sharing)send('request',{value:m.link.mobile?'phone':'view'});break;
  case 'mini':if(remotePending(m.sharing))leaveView();send('mini');break;
  case 'stop':if(remotePending(m.sharing))leaveView();else send('stop',{id:+id});break;
  case 'phoneNav':{
   const k=m.sharing;
   if(!viewingOnly()&&(id==='back'||id==='home')&&ready()&&tab==='remote'&&!leaving&&!m.mini&&
      !dialogKey&&document.hasFocus()&&!document.hidden&&live(k)&&k.side==='phone'&&k.touch&&
      $('viewer')?.classList.contains('loaded')&&$('displayFrame')?.naturalHeight){
      send('phoneNav',{id:k.id,value:id})
   }return
  }
  case 'fullscreen':{
   const viewer=$('viewer');if(!viewer)return;
   const full=viewer.classList.toggle('wide');
   if(full){
     viewer.dataset.foldedBeforeFull=viewer.classList.contains('foldTools')?'1':'0';
     viewer.classList.add('foldTools');
   }else viewer.classList.toggle('foldTools',viewer.dataset.foldedBeforeFull==='1');
   viewer.querySelector('[data-op=viewTools]')?.setAttribute('aria-pressed',String(!viewer.classList.contains('foldTools')));
   const b=viewer.querySelector('[data-op=fullscreen]');
   b.innerHTML=i(full?'mini':'restore')+(full?'还原画面':'放大画面');b.title=b.ariaLabel=full?'还原画面':'放大画面';
   break
  }
  case 'viewScale':case 'viewTools':case 'viewStats':case 'viewOnly':case 'viewCursor':{
   const viewer=$('viewer'),img=$('displayFrame');
   if(!viewer||!img||!live(m?.sharing)||tab!=='remote'||leaving)return;
   const button=viewer.querySelector('[data-op='+op+']');
   if(!button)return;
   if(op==='viewOnly'){
     img.blur();releaseView();
     const only=viewer.classList.toggle('viewOnly');
     $('viewerDirect')?.toggleAttribute('inert',only);
     viewer.querySelector('.shortcutGroup')?.toggleAttribute('inert',only);
     viewer.querySelector('.phoneNav')?.toggleAttribute('inert',only);
     button.setAttribute('aria-pressed',String(only));
   }else if(op==='viewCursor'){
     button.setAttribute('aria-pressed',String(viewer.classList.toggle('hideRemoteCursor')));
   }else if(op==='viewScale'){
     img.blur();
     viewGeometry(img);
     const native=viewer.classList.toggle('nativePixels');
     button.textContent=native?'适应窗口':'1:1';
     button.setAttribute('aria-pressed',String(native));
   }else if(op==='viewTools'){
     const folded=viewer.classList.toggle('foldTools');
     button.setAttribute('aria-pressed',String(!folded));
   }else{
     const stats=$('viewerStats');
     stats.hidden=!stats.hidden;
     button.setAttribute('aria-pressed',String(!stats.hidden));
     clearInterval(statsTimer);statsTimer=0;
     if(!stats.hidden){
       const now=performance.now();
       img.meter.reset(now);paintViewerStats(now);
       statsTimer=setInterval(paintViewerStats,1000);
     }
   }
   return
  }
  case 'request':send('request',{value:side});break;
  case 'edge':if(ready()&&!m.sharing){
   const board=layoutSize?layoutState():canvasBoard();
   const direction=layoutSize?slotSide(board.cells.indexOf('home'),board.cells.indexOf(board.active),board.n,side):canvasDirection(board,side);
   send('request',{value:'edge-'+direction})
  }break;
  case 'gridSize':if(!m.sharing&&['0','3','5'].includes(String(id))){
   layoutSize=Number(id);savePreference('screenGridSize',layoutSize?String(layoutSize):'free')
  }break;
  case 'canvasReset':{
   const [x,y]=canvasBoard().points.get('home');
   canvasView={x:-x,y:-y,z:1};updateCanvas();return
  }
  case 'quality':{
   const k=m.sharing;
   if(live(k)&&k.side==='view'&&m.link.extra?.caps?.desktop&&['saver','balanced','sharp'].includes(id)&&(m.link.extra?.view?.quality||'balanced')!==id){
     send('quality',{id:k.id,value:id});
   }return
  }
  case 'remoteKey':{
   if(!viewerReady())return;
   const entry=remoteShortcuts.find(([code])=>code===id);
   if(!entry)return;
   releaseView();
   for(const [vk,extended] of entry[2])inputMsg({key:{vk,extended,down:true}});
   for(let j=entry[2].length-1;j>=0;j--){const [vk,extended]=entry[2][j];inputMsg({key:{vk,extended,down:false}})}
   return
  }
  case 'sendDirect':{
   const input=$('directText'),val=input?input.value:directDraft;
   if(!m.link.extra?.caps?.desktop)return;
   if(!viewerReady()){toast('远程画面尚未就绪，请稍候再输入');return}
   if(!val.length){toast('请输入要发送的文字');input?.focus();return}
   if(val.length>256){toast('单次最多直接输入 256 个字符');input?.focus();return}
   if(unicodeBad.test(val)||(val.isWellFormed&&!val.isWellFormed())){toast('仅支持单行文字，不能包含换行或控制字符');input?.focus();return}
   releaseView();
   inputMsg({unicode:val});
   directDraft='';
   if(input){input.value='';input.focus({preventScroll:true})}
   return
  }
  case 'publishToggle':{
   const ex=m.link.extra||{};
   if(!ready()||!ex.caps?.shelf)return;
   if(ex.published)send('publish',{ok:false});
   else if(m.queue.length&&!m.outgoing&&!m.packing&&!m.sharing&&!m.unattended_seconds)send('publish',{ok:true});
   return
  }
  case 'fetchSlot':{
   const ex=m.link.extra||{};
   if(ready()&&ex.caps?.shelf&&ex.remote_id&&!ex.waiting&&!m.incoming&&/^\d+$/.test(String(id))&&Number(id)<(ex.remote?.length||0)){
     send('fetch',{id:ex.remote_id,value:String(id)});
   }return
  }
  case 'allowFetch':case 'denyFetch':
   send('answerFetch',{id:+id,ok:op==='allowFetch'});return;
  case 'sendChat':{
   const input=$('chatInput'),val=input?input.value:chatDraft;
   if(!ready()||!m.link.extra?.caps?.chat)return;
   if(!val.trim()){toast('请输入要发送的消息');input?.focus();return}
   if(chatBad.test(val)){toast('消息不能包含换行、控制字符或方向控制符');input?.focus();return}
   if(utf8Len(val)>1024){toast('单条消息不能超过 1024 字节');input?.focus();return}
   if(utf8Len(JSON.stringify({op:'chat',sid:m.sid,value:val}))>4096){toast('消息转义后过长，请适当缩短');input?.focus();return}
   chatDraft='';
   if(input){input.value='';input.focus({preventScroll:true})}
   send('chat',{value:val});
   return
  }
  case 'pick':case 'folder':case 'clear':case 'remove':case 'send':
   if(m.link.extra?.published){toast('请先撤回共享清单');return}
   send(op,{id:+id||0});break;
  case 'permit':case 'deny':send('permit',{id:+id,ok:op==='permit'});break;
  case 'reply':case 'decline':send('reply',{id:+id,ok:op==='reply'});break;
  default:send(op,{id:+id||0})
 }
 render()
}
document.addEventListener('click',e=>{
 const b=e.target.closest('[data-op]');if(!b||b.disabled)return;
 act(b.dataset.op,b.dataset.id)
});
document.addEventListener('input',e=>{
 if(e.target.id==='connectAddress')addressDraft=e.target.value;
 if(e.target.id==='connectPassword')dialPassword=e.target.value;
});
document.addEventListener('submit',e=>{
 if(e.target.id==='remoteFrameRate'){
   e.preventDefault();
   const k=m?.sharing,caps=m?.link.extra?.caps;
   if(tab!=='remote'||m?.mini||leaving||dialogKey||!live(k)||!caps?.frame_rate)return;
   const input=$('remoteFps'),value=frameRateValue(input.value,caps);
   if(value===null){input.setAttribute('aria-invalid','true');toast(caps.custom_frame_rate?'请输入 1–120 的整数，留空为自动':'对端版本不支持此帧率');return}
   input.removeAttribute('aria-invalid');
   input.value=value==='auto'?'':value;
   if(value!==(m.link.extra.view.frame_rate||'auto'))send('frameRate',{id:k.id,value});
   return;
 }
 if(e.target.id==='remoteVideoBitrate'){
   e.preventDefault();
   const k=m?.sharing,caps=m?.link.extra?.caps;
   if(tab!=='remote'||m?.mini||leaving||dialogKey||!live(k)||k.side!=='view'||!caps?.desktop||!caps.video_bitrate)return;
   const input=$('remoteBitrate'),value=videoBitrateValue(input.value);
   if(value===null){input.setAttribute('aria-invalid','true');toast('请输入 1000–50000 kbps，留空为自动');return}
   input.removeAttribute('aria-invalid');
   input.value=value==='auto'?'':value;
   if(Number(value==='auto'?0:value)!==(m.link.extra.view.bitrate||0))send('bitrate',{id:k.id,value});
   return;
 }
 if(e.target.id!=='directConnect')return;
 e.preventDefault();
 if(m?.link.phase||dialogKey)return;
 const value=$('connectAddress').value.trim();
 if(!value){$('connectAddress').focus();return}
 lastDirect={value,pin:$('connectPassword').value};send('dial',lastDirect);
});
document.addEventListener('change',e=>{
 if(e.target.id==='bookGroup'){bookGroup=e.target.value;filterBook()}
 if(e.target.id==='bookKind'){
   $('bookLan').hidden=e.target.value!=='lan';
   $('bookRelay').hidden=e.target.value!=='relay';
 }
 if(e.target.id==='screenChoice'&&!m.sharing&&!m.unattended_seconds){
   const value=e.target.value;
   if(!value||m.screens?.some(s=>s.id===value))send('screenSelect',{value})
 }
 if(e.target.id==='remoteResolution'){
   const k=m?.sharing,value=e.target.value;
   if(tab==='remote'&&!m.mini&&!leaving&&!dialogKey&&live(k)&&k.side==='view'
     &&m.link.extra?.caps?.desktop&&m.link.extra.caps.resolution&&resolutions.some(([res])=>res===value)){
     send('resolution',{id:k.id,value});
   }
 }
 if(e.target.id==='remotePicture'){
   const k=m?.sharing,value=e.target.value;
   if(tab==='remote'&&!m.mini&&!leaving&&!dialogKey&&live(k)&&k.side==='view'
      &&m.link.extra?.caps?.picture_mode&&['snapshot','stream'].includes(value)){
     $('displayFrame')?.blur();
     releaseView();
     send('pictureMode',{id:k.id,value})
   }
 }
 if(e.target.id==='remoteDisplay'){
   const k=m?.sharing,ex=m?.link?.extra;
   if(!live(k)||k.side!=='view'||!ex?.caps?.desktop||leaving)return;
   const slot=Number(e.target.value),list=ex.view?.displays||[];
   if(!Number.isInteger(slot)||slot<0||slot>=list.length||slot===ex.view?.current)return;
   releaseView();
   if(screenSwap)return;
   const img=$('displayFrame'),viewer=$('viewer');
   if(img&&viewer){
     img.blur();
     if(frameLoad){queuedFrame=null;frameLoad.abort.abort();finishFrame(frameLoad)}
     clearTimeout(frameTimer);
     img.removeAttribute('src');img.jpegTag=null;
     viewer.classList.remove('loaded');
     viewer.querySelector('.viewport p').textContent='等待新屏幕画面…';
     $('frameState').textContent='切换中';
     const previous={sid:m.sid,id:k.id};
     screenSwap={...previous,timer:setTimeout(()=>{finishScreenSwap();window.frame(previous.sid,previous.id)},5000)}
   }
   send('switchDisplay',{id:k.id,value:String(slot)});
   toast('正在切换到「'+list[slot]+'」')
 }
});
document.addEventListener('input',e=>{
 if(e.target.id==='bookSearch'){
   bookSearch=e.target.value;filterBook()
 }
 if(e.target.id==='chatInput')chatDraft=e.target.value;
 if(e.target.id==='directText')directDraft=e.target.value;
});
document.addEventListener('keydown',e=>{
 if(e.key==='Escape'&&panel){panel='';bookDraft=bookPreset=null;modal()}
 if(e.key==='Enter'&&!e.isComposing&&e.keyCode!==229&&e.target.tagName==='INPUT'){
    if(e.target.id==='ip'||e.target.id==='dialPass')act('dial');if(e.target.id==='hostPassword')act('savePassword');if(e.target.id==='name')act('saveName');if(e.target.id==='accountPassword')act('accountLogin');if(e.target.id==='udpStun')act('udpSet');
    if(e.target.id==='chatInput'){e.preventDefault();act('sendChat')}
    if(e.target.id==='directText'){e.preventDefault();act('sendDirect')}
    if(e.target.id==='wakeMac'){e.preventDefault();act('bookWake',bookDraft?.id)}
 }
});
window.ipc.postMessage("ready");
