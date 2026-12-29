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
const titles={files:'文件互传',keys:'键鼠共享',remote:'远程桌面',book:'设备簿',history:'传输记录',settings:'设置',guide:'使用教程'};
let m,tab='files',panel='',side='right',lastNote=0,timer,dialogKey='',beforeGuide='files';
let networkTarget=null,trustHintSid=-1;
const navigation=['files','keys','remote','book','history'];
let bookDraft,bookPreset,bookSearch='',bookGroup='';
let chatDraft='',directDraft='',lastSid=-1,lastChatSig='';
const chatBad=/[\u0000-\u001f\u007f-\u009f\u2028-\u202e\u2066-\u2069]/;
const unicodeBad=/[\u0000-\u001f\u007f-\u009f\u2028\u2029]/;
const utf8Len=s=>new TextEncoder().encode(s).length;
const qualities=[['saver','省流'],['balanced','均衡'],['sharp','清晰']];
const frameRates=[['auto','自动'],['5','5 fps'],['10','10 fps'],['15','15 fps']];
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
if(!Object.hasOwn(themes,theme))theme='auto';
const systemSkin=()=>darkQuery?.matches?'night':'mint';
const animated=()=>motion&&!reduceQuery?.matches;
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
 const easing='cubic-bezier(.16,.84,.26,1)';
 animateOnce($('header').querySelector('h1'),[
  {opacity:.28,translate:direction*13+'px 2px'},{opacity:1,translate:'0 0'}
 ],{duration:245,easing});
 const elements=document.querySelectorAll('#hero .hero,#hero .quick>.row,#page .grid>.card,#page>.rows>.sheet,#page>.rows>.hero,#page>.sheet,#page .lesson,#page>.preferences>.sheet');
 for(const [n,el] of Array.from(elements).slice(0,8).entries()){
  animateOnce(el,[
   {opacity:.38,translate:direction*9+'px 15px',scale:.987},
   {opacity:1,translate:'0 0',scale:1}
  ],{duration:330,delay:Math.min(n,4)*32,easing,fill:'backwards'})
 }
}
function slideDevices(positions){
 if(!positions||!animated()||tab!=='keys')return;
 document.querySelectorAll('.displayUnit').forEach((d,n)=>{
    const a=positions[n],b=d.getBoundingClientRect();
    if(!a||!b.width||!b.height)return;
    const dx=a.x+a.width/2-b.x-b.width/2,dy=a.y+a.height/2-b.y-b.height/2;
    animateOnce(d,[
      {translate:dx+'px '+dy+'px',scale:String(a.width/b.width)},
      {translate:'0 0',scale:'1'}
    ],{duration:320,easing:'cubic-bezier(.24,.86,.32,1.12)'})
 })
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
function drag(on){$('drop').classList.toggle('show',on)}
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
  if(live(m?.sharing)&&(!live(data.sharing)||data.mini||data.sid!==m.sid||data.sharing?.id!==m.sharing?.id)){resetView();put('page','')}
  const first=!m,connected=m?.link.phase!=='ready'&&data.link.phase==='ready';
  if(connected&&data.link.encrypted)trustHintSid=data.sid;
  if(data.link.phase!=='ready')trustHintSid=-1;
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
const clearWarning='文件内容未加密，仅在可信局域网使用。键鼠和文字仍加密。';
function encryptionToggle(){
 const on=!!m.config.encrypted;
 const hint=m.link.phase?'请断开后更改':'直连文件加密';
 return `<button data-op="encrypt" class="toggle" role="switch" aria-checked="${on}" aria-label="直连文件加密" title="${hint}" ${m.link.phase?'disabled':''}><span></span></button>`
}
function protection(){
 const encrypted=m.link.phase?m.link.encrypted:m.config.encrypted;
 const desc=!encrypted?clearWarning:m.link.route==='中继'?'中继始终加密。':'文件、键鼠和文字均加密。两端设置须一致。';
 return `<div class="privacy ${encrypted?'secure':''}">${i('lock')}<b>直连文件加密</b>${encryptionToggle()}<span class="grow">${desc}</span></div>`
}
function hero(){
 const l=m.link,visible=m.config.visible,n=m.peers.length,p=m.peers[0];
 let tag='局域网发现中',title='寻找附近的设备',desc='在同一局域网的电脑或安卓手机上打开连屿。',act=btn('manual','手动连接','plus','primary'),mode='wait';
 if(l.phase==='ready'){
   tag=l.route+' · '+(l.encrypted?'文件已加密':'文件未加密');title=l.peer;desc=`${esc(l.addr)}　·　${l.mobile?'安卓手机':'电脑'} · 双向传输`;
   act=btn('quit','断开连接','link','white');mode='';
 }else if(l.phase){
   tag=l.route;title=l.phase==='verify'?'等待双方确认':l.route==='中继'?'正在匹配中继两端':'正在建立连接';desc=esc(l.addr);act=btn('quit','取消连接','','white')
 }else if(!visible){
   tag='发现已暂停';title='仅主动连接';desc='开启可见性后，其他设备可以找到你。';act=btn('show','开启发现','wifi','primary')+btn('manual','手动连接','','white');mode='off'
 }else if(n){
   tag=m.lan_auto_direct?'同网直连试验中':'发现 '+n+' 台设备';title=n===1?p.name:'选择附近的设备';desc=n===1?esc(p.route+'  ·  '+p.ip+(p.auto_direct?' · 同网直连试验':'')):esc(m.peers.slice(0,3).map(x=>x.name).join('、'));
   act=(n===1?btn('direct','连接设备','link','primary',p.ip):btn('near','查看设备','pc','primary'))+btn('manual','手动连接','','white');mode=''
 }else if(m.lan_auto_direct){
   tag='同网直连试验中';desc='等待同局域网设备也开启此开关，发现彼此即自动直连并跳过验证码（远控和传文件仍各自确认）。';
 }
 if(!l.phase&&visible&&typeof m.lan_auto_direct==='boolean'){
   act+=btn('lanAutoToggle',m.lan_auto_direct?'同网自动直连：开':'同网自动直连','wifi',m.lan_auto_direct?'primary':'white');
 }
 return `<div class="hub"><div class="hero"><div class="intro"><div class="tag ${mode}"><span class="dot"></span>${esc(tag)}</div><h2>${text(title)}</h2><p class="ell selectable">${desc}</p><div class="buttons">${act}</div></div><div class="art">${art}</div></div>${quickActions()}</div>${protection()}`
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
 if(!ready())return '连接后可开启 · 仅本次会话';
 if(c.enabled)return m.link.mobile?'文字共享中 · 手机侧需点按':'自动共享中 · 文字与文件';
 if(c.local)return '已授权，等待对方开启';
 if(c.remote)return '对方已开启，等待本机授权';
 return m.link.mobile?'与安卓手机共享文字':'双方开启后可跨端复制粘贴'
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
function quickActions(){
 const mobile=m.link.mobile,s=m.sharing;
 const detail=s?shareTitle(s):mobile?'从手机发起触控请求':'选择屏幕方位，移到边缘切换';
 return `<div class="quick">
   <div class="row ${m.clip?.enabled?'enabled':''}"><span class="square">${i('clip')}</span><div class="grow"><b>共享剪贴板</b>${text(clipLabel(),'fine muted')}</div>${clipToggle()}</div>
   <button class="row" data-op="keys"><span class="square blue">${i(mobile?'phone':'edge')}</span><span class="grow"><b>${mobile?'手机触控':'鼠标跨屏'}</b>${text(detail,'fine muted')}</span>${i('arrow')}</button>
 </div>`
}
function filePage(){
 const out=m.outgoing,q=out?.items||m.queue,r=m.incoming,has=!!q.length,last=lastReceived();
 const ex=m.link.extra||{},caps=ex.caps||{},published=ex.published||0;
 const left=m.packing?`<div class="empty">${fileArt}<b>正在打包文件夹…</b>${btn('unpack','取消打包','','text')}</div>`:has?items(q,!out,!!published):`<div class="dropzone" data-op="pick">${fileArt}<b>拖放文件到这里</b><div class="buttons">${btn('pick','选择文件','','text',0,!!published)}<small>或</small>${btn('folder','添加文件夹','','text',0,!!published)}</div></div>`;
 const shelfBar=ready()&&caps.shelf&&(published||!out&&!m.packing)?(published?`<div class="shelfBar published"><span class="badge">${i('check')} 清单已共享 · 取件需本机逐项确认</span>${btn('publishToggle','撤回共享清单','close','white tiny')}</div>`:`<div class="shelfBar"><span class="fine muted">可共享待发清单，对方只能逐项申请取件</span>${btn('publishToggle','共享待发清单','link','white tiny',0,!has||!!m.sharing||!!m.unattended_seconds)}</div>`):'';
 const actions=out?out.phase==='wait'?btn('cancel','等待接收 · 取消','','white foot',out.id):progress(out,'sendMeter','发送进度'):btn(has&&!ready()?'connect':'send',has?(ready()?'发送 '+q.length+' 项 · '+sum(q):'连接设备后发送'):'发送文件','send','primary foot',0,!has||m.packing||!!published||(!ready()&&!!m.link.phase));
 const receive=r?items(r.items)+(r.phase==='active'?progress(r,'receiveMeter','接收进度'):''):last?`<div class="row received"><span class="badge">${i('check')} 已接收</span>${text(last.peer,'fine muted')}</div>`+items(last.items)+btn('copyLast','复制文件到剪贴板','copy','white foot'):`<div class="empty">${boxArt}<b>暂无接收任务</b><small>接收后，可复制文件并在其他位置粘贴</small></div>`;
 const showShelf=ready()&&!!caps.shelf,showChat=ready()&&!!caps.chat;
 const remote=Array.isArray(ex.remote)?ex.remote:[];
 const shelfCard=showShelf?`<article class="card shelfCard">${rowTitle('对方共享文件','folder',ex.waiting?'<span class="badge">等待对方同意发送…</span>':remote.length?`<small class="muted">${remote.length} 项</small>`:'')}${remote.length?`<div class="list shelfList">${remote.map((f,idx)=>`<div class="row item"><span class="square">${i('file')}</span><div class="grow"><b>${text(f.name)}</b><small>${sizes(f.size)}</small></div>${btn('fetchSlot','申请取件','recv','white tiny',idx,!!ex.waiting||!!r)}</div>`).join('')}</div>`:`<div class="empty compactEmpty"><b>对方暂未共享待发清单</b><small>对方共享清单后，可在此逐项申请取件</small></div>`}</article>`:'';
 const messages=Array.isArray(ex.messages)?ex.messages:[];
 const chatCard=showChat?`<article class="card chatCard">${rowTitle('会话聊天','chat','<small class="muted">最近 32 条 · 仅本次连接可见，不写入剪贴板或磁盘</small>')}<div class="chatList" role="log" aria-live="polite" aria-label="会话聊天记录">${messages.length?messages.map(msg=>`<div class="chatMsg ${msg.mine?'mine':''}"><div class="chatBubble selectable">${esc(msg.text)}</div></div>`).join(''):'<div class="empty compactEmpty"><small>暂无消息，可发送单行文字与对方沟通</small></div>'}</div><div class="chatForm"><input id="chatInput" type="text" maxlength="1024" autocomplete="off" spellcheck="false" placeholder="发送单行消息…" aria-label="输入会话消息">${btn('sendChat','发送','send','primary tiny')}</div></article>`:'';
 const extraRow=showShelf||showChat?`<div class="grid extraGrid ${showShelf&&showChat?'':'single'}">${shelfCard}${chatCard}</div>`:'';
 return `<div class="grid"><article class="card">${rowTitle('发送文件','send',has&&!out&&!m.packing?`<div class="row">${btn('pick','添加','plus','text',0,!!published)}${btn('clear','清空','','text',0,!!published)}</div>`:'')}${left}${shelfBar}${actions}</article>
 <article class="card">${rowTitle('接收文件','recv',btn('history','查看记录','history','text'))}${receive}</article></div>${extraRow}`
}
const screenSlots=['right','bottom-right','bottom','bottom-left','left','top-left','top','top-right'];
const slotXY=s=>[s.includes('left')?-1:s.includes('right')?1:0,s.includes('top')?-1:s.includes('bottom')?1:0];
function monitor(isPeer,name,locked){
 const id=isPeer?'peer':'home',colors=isPeer?['#6d80bd','#b8c7fd','#ffdbb4','#7588bd','#4b65a3','#273d76']:['#55b9b1','#a1e6d4','#f7dfaa','#41a8aa','#22888a','#045b63'];
 return `<div class="displayUnit ${id}" id="display-${id}" ${isPeer&&!locked?'role="button" tabindex="0" aria-label="拖动调整位置，或使用方向键和左右旋转按钮"':''}>
  <div class="bezel"><svg viewBox="0 0 210 120" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
   <defs><linearGradient id="sky-${id}" x1=".3" y1="0" x2=".7" y2="1"><stop stop-color="${colors[0]}"/><stop offset=".6" stop-color="${colors[1]}"/><stop offset=".88" stop-color="${colors[2]}"/></linearGradient></defs>
   <rect width="210" height="120" fill="url(#sky-${id})"/><circle cx="161" cy="33" r="17" fill="#fffacd" opacity=".94"/>
   <path d="M0 63 Q34 25 59 43 T117 67 Q146 55 158 63 T210 57 V120 H0Z" fill="${colors[3]}"/>
   <path d="M0 84 Q30 57 58 67 T109 86 Q128 64 148 61 T210 44 V120 H0Z" fill="${colors[4]}"/>
   <path d="M0 81 Q28 67 64 80 T124 91 Q157 72 171 74 T210 63 V120 H0Z" fill="${colors[5]}"/>
   <path d="M10 105 Q68 83 116 99 T215 78 v42 H0Z" fill="#021a32" opacity=".16"/>
  </svg><small>${isPeer?'对方':'本机'}</small><b>${text(name)}</b></div><div class="stand"></div></div>`
}
function layoutDiagram(active,locked){
 const [x,y]=slotXY(active);
 return `<div class="studio ${y?'vertical':''} ${locked?'locked':''}" style="--x:${x};--y:${y}" aria-label="显示器布局">
 <div class="studioHint">${i('edge')} ${locked?'共享中，停止后可调整位置':'拖动对方屏幕调整位置'}</div>
 ${monitor(false,m.config.name,true)}${monitor(true,m.link.peer||'另一台电脑',locked)}
 <div class="dragLabel" role="status"></div></div>`
}
function keyPage(){
 const s=m.sharing,l=m.link,mobile=l.mobile||s?.side==='mobile',passive=s?.phase==='receiving',edge=s?.side?.startsWith('edge-');
 const active=passive?opposite[sideOf(s)]:sideOf(s),locked=!!s;
 const map=mobile?`<div class="mobilePair"><span>${i('phone')} 安卓触控板</span>${i('files')}<span>${i('pc')} 本机</span></div>`:layoutDiagram(active,locked);
 const switchable=!mobile&&ready()&&(!s||edge&&!passive);
 const edgeSwitch=`<button class="toggle big" role="switch" aria-checked="${!!edge}" aria-label="边缘切换" data-op="${edge?'stop':'edge'}" data-id="${s?.id||0}" ${!switchable?'disabled':''}><span></span></button>`;
 const angle=screenSlots.indexOf(active)*45;
 const direction=`<div class="dial">${btn('prev','逆时针','arrow','icon',0,locked)}<b><span style="transform:rotate(${angle}deg)">${i('arrow')}</span>${positions[active][0]}</b>${btn('next','顺时针','arrow','icon',0,locked)}</div>`;
 const caption=passive?'对方已获授权，按 Esc 立即停止。':mobile?'在安卓端「遥控」发起请求，电脑同意后即可使用。':!ready()?'先连接电脑，再开启跨屏共享。':s?shareTitle(s):`开启后，指针移至本机的 <b>${gate(active)}</b> 即可切换。从对方的 <b>${gate(opposite[active])}</b> 返回。`;
 const action=s?btn('stop',s.phase==='asking'?'取消请求':'停止共享','stop','danger',s.id):!ready()?btn('connect','连接电脑','link','primary',0,!!l.phase):mobile?'':btn('request','立即控制','keys','white');
 return `<div class="rows"><section class="sheet keySheet">
 <div class="space"><div class="grow"><h3>${mobile?'手机触控':'边缘切换'}</h3><p>${caption}</p></div>${mobile?'':edgeSwitch}</div>
 ${map}
 <div class="space">${mobile?'':direction}<div class="buttons">${action}</div></div></section>
 <section class="sheet keyTips">${rowTitle('共享选项','guide',btn('guide','使用教程','arrow','text'))}
 <p>这里只传键鼠，不传画面。${mobile?'':'「立即控制」会跳过边缘等待，仍需对方同意。要看对方屏幕，请选择「远程桌面」。'}</p>
 <p>双方都可以按 <kbd>Esc</kbd> 结束共享。切换前请确认屏幕方向，勿在共享时输入敏感信息。</p></section></div>`
}
let moving;
function arrange(e){
 const peer=$('display-peer');
 if(!peer||!e.target.closest('#display-peer')||m.sharing||e.button!==0||!e.isPrimary)return;
 const a=$('display-home').getBoundingClientRect(),b=peer.getBoundingClientRect();
 moving={peer,id:e.pointerId,x:a.left+a.width/2,y:a.top+a.height/2,dx:e.clientX-b.left-b.width/2,dy:e.clientY-b.top-b.height/2,slot:side};
 peer.focus({preventScroll:true});peer.setPointerCapture(e.pointerId);peer.closest('.studio').classList.add('moving');
}
function arrangeMove(e){
 const d=moving;if(!d||!d.peer.isConnected||d.id!==e.pointerId||m.sharing)return;
 const area=d.peer.closest('.studio'),r=area.getBoundingClientRect();
 const x=e.clientX-d.dx,y=e.clientY-d.dy;
 const h=d.peer.offsetHeight/2,w=d.peer.offsetWidth/2;
 d.peer.style.left=Math.min(r.width-w,Math.max(w,x-r.left))+'px';
 d.peer.style.top=Math.min(r.height-h,Math.max(h,y-r.top))+'px';
 if(Math.hypot(x-d.x,y-d.y)>30)d.slot=screenSlots[(8+Math.round(Math.atan2(y-d.y,x-d.x)*4/Math.PI))%8];
 area.querySelector('.dragLabel').textContent='松开置于'+positions[d.slot][0];
}
function arrangeEnd(e){
 if(!moving||moving.id!==e.pointerId)return;
 const d=moving;moving=null;
 const from=animated()?Array.from(document.querySelectorAll('.displayUnit'),el=>el.getBoundingClientRect()):null;
 d.peer.closest('.studio')?.classList.remove('moving');if(d.peer.isConnected)d.peer.closest('.studio').querySelector('.dragLabel').textContent='';d.peer.removeAttribute('style');
 if(!m.sharing&&e.type==='pointerup'&&d.peer.isConnected){act('position',d.slot);slideDevices(from)}
}
function rotateScreen(step){
 if(m.sharing||tab!=='keys')return;
 const from=animated()?Array.from(document.querySelectorAll('.displayUnit'),el=>el.getBoundingClientRect()):null;
 act('position',screenSlots[(screenSlots.indexOf(side)+8+step)%8]);slideDevices(from);
 $('display-peer')?.focus({preventScroll:true})
}
document.addEventListener('pointerdown',arrange);
document.addEventListener('pointermove',arrangeMove);
for(const name of ['pointerup','pointercancel','lostpointercapture'])document.addEventListener(name,arrangeEnd);
document.addEventListener('keydown',e=>{
 if(e.target.id!=='display-peer'||m.sharing)return;
 const chosen={ArrowUp:'top',ArrowDown:'bottom',ArrowLeft:'left',ArrowRight:'right'}[e.key];
 if(chosen){e.preventDefault();act('position',chosen);$('display-peer')?.focus({preventScroll:true})}
 else if([' ','Enter'].includes(e.key)){e.preventDefault();rotateScreen(e.shiftKey?-1:1)}
});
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
 return `<label>本机将共享的屏幕<select id="screenChoice" ${(!m.screens?.length||m.sharing||m.unattended_seconds)?'disabled':''}>
   <option value="" ${id?'':'selected'}>自动选择主显示器</option>
   ${id&&!selected?`<option value="${esc(id)}" selected disabled>所选显示器已经断开</option>`:''}
   ${(m.screens||[]).map(s=>`<option value="${esc(s.id)}" ${s.id===id?'selected':''}>${esc(s.label)}${s.primary?' · 主屏':''}</option>`).join('')}
 </select></label><small>本次运行生效。共享期间锁定该选择；屏幕变化会停止共享，不会自动发送其他屏幕。</small>`
}
function syncViewerControls(k){
 if(!live(k))return;
 const caps=m.link.extra?.caps||{},view=m.link.extra?.view||{};
 put('viewerRate',caps.frame_rate?`<label class="ratePicker"><span>帧率</span><select id="remoteFps" aria-label="帧率上限" title="手动限制发送端采样频率，不保证实际帧率">${frameRates.map(([rate,label])=>`<option value="${rate}">${label}</option>`).join('')}</select></label>`:'');
 const select=$('remoteFps');
 const rate=frameRates.some(([value])=>value===view.frame_rate)?view.frame_rate:'auto';
 if(select&&select.dataset.applied!==rate){
   select.dataset.applied=rate;
   select.value=rate;
 }
 if(k.side!=='view')return;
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
 <div class="space viewerTop"><div class="row grow"><span class="dot"></span>${text(l.peer,'grow')}${!phone&&caps.frame_pulse?'<span class="badge smartVideo" title="画面不变时优先传光标和心跳，保持原画质量">智能省流</span>':''}<small id="frameState">等待首帧</small></div><div id="viewerRate"></div>${phone&&k.touch?`<div class="phoneNav">${btn('phoneNav','返回','back','white tiny','back',true)}${btn('phoneNav','主页','home','white tiny','home',true)}</div>`:''}${btn('fullscreen','放大画面','restore','white tiny')}${btn('stop','结束远控','stop','danger tiny',k.id)}</div>
 ${phone?'':`<div class="viewerBar" id="viewerControls"><div class="remoteTools"><div id="viewerQuality" class="qualityWrap"></div><div id="viewerDisplay" class="displayWrap"></div><div class="shortcutGroup" role="group" aria-label="常用快捷键">${remoteShortcuts.map(([id,label])=>btn('remoteKey',label,'','white tiny',id,true)).join('')}</div></div><div class="directRow" id="viewerDirect" ${caps.desktop?'':'hidden'}><input id="directText" type="text" maxlength="256" autocomplete="off" spellcheck="false" placeholder="直接输入中文或符号（不经剪贴板）" aria-label="直接输入中文或符号">${btn('sendDirect','直接输入','','primary tiny',0,true)}</div></div>`}
 <div class="viewport"><p>等待对方共享画面…</p><div class="frameStage"><div class="surface" id="surface"><img id="displayFrame" tabindex="-1" alt="远程画面" draggable="false"><svg id="cursor" width="18" height="23" viewBox="0 0 18 23"><path d="M1 1V19L6 15L10 22L14 20L10 13H17Z" stroke="white" stroke-width="1.5" fill="#17282e"/></svg></div></div></div>
 <div id="viewerStats" class="viewerStats" aria-label="接收统计" title="统计本端解码更新与对应 JPEG 负载，不含心跳、协议开销或往返延迟。" hidden></div>
 <div class="row remoteHint">${i(phone?'phone':'keys')}<span class="grow">${phone?(k.touch?'左键点按或拖动；聚焦画面后可用滚轮滑动。敏感页面请由手机本人操作。':'手机只允许查看画面。若要操作，请结束后重新请求并在手机上允许触控。'):'单击画面聚焦；移开焦点即暂停输入。'} 按 <kbd>Esc</kbd> 结束会话。</span><div class="viewerLocalActions" role="group" aria-label="本地观看选项"><button class="white tiny" data-op="viewScale" aria-pressed="false" title="按原始像素显示，超出窗口可用滚动条查看">1:1</button>${phone?'':'<button class="white tiny" data-op="viewTools" aria-pressed="false">收起工具</button>'}<button class="white tiny" data-op="viewStats" aria-pressed="false">接收统计</button></div></div></section>`;
 const ask=remotePending(k)&&k.phase==='asking',receiving=k?.side==='view'&&k.phase==='receiving';
 const main=ask?btn('stop','取消请求','stop','white',k.id):receiving?btn('stop','停止共享','stop','danger',k.id):!ready()?btn('connect','连接设备','link','primary',0,!!l.phase):btn('viewRequest',l.mobile?'查看手机':'请求远程控制',l.mobile?'phone':'remote','primary',0,!!k);
 const title=ask?'等待对方允许':receiving?'正在共享选定的屏幕':ready()?'远程操作 '+l.peer:'查看并操作其他设备';
 const desc=receiving?'对方可以看见屏幕并操作本机。按 Esc 立即结束。':k&&!ask?'请先结束当前的键鼠共享。':l.mobile?'手机端确认后可查看画面；单独授权后还能点按和滑动。':'对方确认后，查看电脑或手机画面并进行操作。';
 return `<div class="rows"><section class="hero remoteCover"><div class="intro"><div class="tag"><span class="dot"></span>${ready()?esc(l.route):'Windows · Android'}</div><h2>${text(title)}</h2><p>${desc}</p><div class="buttons">${main}${l.phase?'':btn('usbPhone','USB 控制手机','phone','white')+btn('relay','自建中继','relay','white')}</div></div><div class="art">${art}</div></section>
 <section class="sheet remoteNotes">${rowTitle('开始之前','lock',btn('guide','远控教程','guide','text'))}
 <p><b>连接</b>　同网优先直连。异地可手填虚拟网地址，或使用自建中继。请核对双方验证码。</p>
 <p><b>权限</b>　仅本次授权，双方都可停止。共享期间请关闭私人窗口。</p>
 ${l.mobile?`<p><b>投屏</b>　在手机上确认系统投屏，每次最长 10 分钟。通知栏可随时结束，锁屏或旋转时需重新申请。</p>
 <p><b>触控</b>　手机本人手动启用连屿手势服务并选择「投屏并触控」后，可操作桌面与普通第三方应用。锁屏、授权、设置等系统界面需在手机上操作，请勿打开敏感内容。</p>`:`
 <p><b>画面</b>　每次只共享一块屏幕，由被控端选择。锁屏、管理员权限提示或受保护内容需对方在本机处理。</p>
 <p><b>关屏</b>　关闭显示器后，只有 Windows 仍识别选定的屏幕、保持唤醒且已解锁时才能继续。关机或睡眠时无法连接。</p>
 ${screenOption()}`}</section></div>`
}
let lastPoint=-Infinity,scheduled=0,frameTimer=0,frameLoad=null,queuedFrame=null,leaving=false;
let statsTimer=0;
// BEGIN VIEWER MEASUREMENT
class ViewerMeter {
 reset(now){this.since=now;this.frames=0;this.bytes=0}
 record(bytes){this.frames++;this.bytes+=bytes}
 sample(now){
   const elapsed=now-this.since;
   if(!Number.isFinite(elapsed)||elapsed<=0)return null;
   const result={fps:this.frames*1000/elapsed,kib:this.bytes*1000/(1024*elapsed)};
   this.reset(now);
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
 const route=m?.link?.route||'当前连接';
 const sampled=img.meter.sample(now);
 stats.textContent=$('viewer')?.classList.contains('loaded')&&img.naturalHeight
   ?[route,img.naturalWidth+'×'+img.naturalHeight,sampled?sampled.fps.toFixed(1)+' fps 解码 · '+sampled.kib.toFixed(1)+' KiB/s JPEG':'采样中'].join(' · ')
   :route+' · 等待有效画面';
}
const pointQueue=[];
const focusLive=()=>live(m?.sharing)&&!leaving&&tab==='remote'&&!m.mini&&document.hasFocus()&&!document.hidden&&document.activeElement===$('displayFrame')&&!dialogKey&&$('viewer')?.classList.contains('loaded');
const viewerReady=()=>!leaving&&live(m?.sharing)&&m.sharing.side==='view'&&tab==='remote'&&!m.mini&&!dialogKey&&!!$('viewer')?.classList.contains('loaded');
function inputMsg(event){
 if(!leaving&&live(m?.sharing)&&m.sharing.side==='view')send('viewInput',{id:m.sharing.id,value:JSON.stringify(event)})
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
function resetView(){
 queuedFrame=null;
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
function queuePoint(img,e){
 const r=img.getBoundingClientRect();
 if(!r.width||!r.height)return;
 const norm=n=>Math.round(Math.max(0,Math.min(1,n))*65535);
 const point={x:norm((e.clientX-r.left)/r.width),y:norm((e.clientY-r.top)/r.height)};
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
   if(statsTimer)img.meter.record(load.bytes);
   img.frameSeen(load.x,load.y)
 };
 img.onfocus=state;img.onblur=()=>{releaseView();if(img.isConnected)state()};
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
   img.setPointerCapture(e.pointerId);queuePoint(img,e);
   if(focusLive())orderedInput({mouse:{button:['left','middle','right'][e.button],down:true}})
 };
 img.onpointermove=e=>{if(e.isPrimary&&focusLive())queuePoint(img,e)};
 img.onpointerup=e=>{
   if(e.isPrimary&&focusLive()&&e.button>=0&&e.button<3)orderedInput({mouse:{button:['left','middle','right'][e.button],down:false}})
 };
 img.onpointercancel=releaseView;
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
const wantsFrame=(sid,id)=>m?.sid===sid&&m.sharing?.id===id&&live(m.sharing)&&!m.mini&&tab==='remote'&&!leaving;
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
   <div class="space"><b>${i('wifi')} 本机网络</b>${btn('diagnose',busy?'处理中…':'运行诊断','tools','white tiny',0,busy||!!m.link.phase)}</div>
   <p class="selectable">${m.nics.map(n=>esc(n.route+' · '+n.ip)).join('<br>')||'未发现可用的局域网 IPv4，请检查网络连接。'}</p>
   ${busy?'<div class="sweep"></div>':report?`<pre class="netReport selectable">${esc(report)}</pre>`:''}
   <p>${!m.config.visible?'本机未开启可见性，请到「设置 → 网络与诊断」打开。':esc(m.listen_error||m.discovery_error||'诊断只读，无需管理员权限。可用另一端手动连接本机 IP，确认是哪一端的入站连接受阻。')}</p>
   </div>`
}
function appearance(){
 const noMotion=!!reduceQuery?.matches;
 return `<section class="sheet looks">${rowTitle('主题色彩','palette',`<small>${theme==='auto'?'当前 · '+themes[systemSkin()]:'仅保存在本机'}</small>`)}
 <div class="palette">${Object.entries(themes).map(([id,name])=>`
  <button class="swatch" data-op="theme" data-id="${id}" aria-pressed="${id===theme}" aria-label="${name}">
    <span class="sample ${id==='auto'?'system':''}" data-skin="${id==='auto'?systemSkin():id}" aria-hidden="true">
      <span class="sampleMenu"></span><span class="sampleScene"><svg viewBox="0 0 120 64" preserveAspectRatio="none"><circle cx="90" cy="21" r="11" fill="var(--sun)"/><path d="M0 35Q20 17 42 29T84 36Q105 22 120 28V64H0Z" fill="var(--accent)" opacity=".4"/><path d="M0 35Q27 43 48 39T90 44Q103 52 120 49V64H0Z" fill="var(--accent)"/><path d="M0 52Q23 65 65 51T120 49V64H0Z" fill="var(--accent2)" opacity=".84"/></svg></span>
    </span><span class="swatchName">${name}${i('check')}</span>
  </button>`).join('')}</div></section>
  <section class="sheet"><div class="row"><div class="grow"><b>界面动效</b><p>${noMotion?'Windows 已开启减少动态效果，连屿将尊重此设置。':'页面切换、连接成功、拖放、弹窗和传输进度都有独立反馈。'}</p></div>
   <button data-op="motion" role="switch" class="toggle" aria-checked="${animated()}" aria-label="界面动效" ${noMotion?'disabled':''}><span></span></button></div></section>`
}
function settings(){
 const c=m.config,l=m.link,locked=!!l.phase;
 const line=(a,b,right='')=>`<div class="row"><div class="grow"><b>${a}</b><p class="selectable">${esc(b)}</p></div>${right}</div>`;
 let content='';
 if(section==='look')content=appearance();
 if(section==='general')content=`<section class="sheet">
 ${rowTitle('此电脑','pc')}
 ${line('设备名称',c.name,btn('rename','修改','edit','white',0,locked))}
 ${m.device_id?line('设备 ID',spaced(m.device_id),btn('copyId','复制 ID','copy','white')):''}
 ${line('接收文件夹',c.dir,btn('open','打开','folder','white')+btn('dir','更改','','white',0,!!m.incoming))}
 ${line('小组件','收起后保留连接和传输。你发起的远控会结束；对方查看本机主屏和共享剪贴板则会继续。',btn('mini','收起','mini','white'))}
 </section><section class="sheet">${line('连屿 Linkloom · 0.7.0','直连和自建中继不要求登录。',btn('guide','使用教程','guide','white'))}</section>`;
 if(section==='network')content=`<section class="sheet">
 ${rowTitle('网络与诊断','wifi',btn('repair','连接修复','tools','white',0,locked))}
 ${line('局域网可见','允许附近设备发现并主动连接本机。关闭不影响当前连接。',btn(c.visible?'hide':'show',c.visible?'已开启':'已关闭','',c.visible?'primary':'white'))}
 ${networkSummary()}
 </section><section class="sheet">
 ${line('直连 · TCP / UDP 47830','已配置虚拟网卡时，可填 ZeroTier 等虚拟网络地址。',btn('manual','手动连接','link','white',0,locked))}
 ${typeof m.lan_auto_direct==='boolean'?line('同局域网自动直连 · 登录前试验','仅本次运行，仅限同一局域网。两端同时开启且加密设置一致时，发现彼此即自动直连并跳过验证码；单端开启仍需核对验证码。远控和传文件仍各自确认，断开后自动关闭。',btn('lanAutoToggle',m.lan_auto_direct?'已启用 · 关闭':'开启同网直连','wifi',m.lan_auto_direct?'primary':'white',0,locked||(!m.lan_auto_direct&&!c.visible))):''}
 ${typeof m.rtc_enabled==='boolean'?line('WebRTC 局域网直连 · 实验性','仅本次运行。两端都要开启本选项和直连文件加密；不使用公网 STUN/TURN。无法建立时保留原连接。',btn('rtcToggle',m.rtc_enabled?'已启用 · 关闭':'尝试 WebRTC','wifi',m.rtc_enabled?'primary':'white',0,locked||(!m.rtc_enabled&&!c.encrypted))):''}
 ${line('自建中继 · TCP 47831','网络无法直接互访时，用同一服务器和实例密钥，按设备 ID 邀请。',btn('relay','自建中继','relay','white',0,locked))}
 ${line('UDP 直连尝试',m.udp_stun?'本次运行已设置 STUN：'+m.udp_stun:'默认关闭。双方核验后才尝试，以加密 QUIC 连接；准备失败时保留 TCP 中继。',btn('udpOpen',m.udp_stun?'修改 STUN':'配置 STUN','wifi','white',0,locked)+(m.udp_stun?btn('udpOff','关闭','','white',0,locked):''))}
 </section>`;
 if(section==='privacy')content=`<section class="sheet">${rowTitle('连接安全','lock')}
 ${line('直连文件加密',(c.encrypted?'直连文件会加密。':clearWarning)+' 两端须一致，断开后再修改。中继始终加密。',encryptionToggle())}
 ${line('共享剪贴板',clipLabel()+'。双方都授权后才会共享，断开自动关闭。',clipToggle())}
 </section><section class="sheet">${rowTitle('远程访问','remote')}
 ${line('身份核对','每次连接都要核对三组验证码。中继临时密码不代替双方确认，也不能自动授权控制。')}
 ${line('键鼠与画面',m.sharing?shareTitle(m.sharing)+'。随时可停止。':'只在明确同意后开启一次。系统锁屏、UAC 授权或管理员窗口需要本机本人处理。',m.sharing?btn('stop','停止共享','stop','danger',m.sharing.id):btn('remote','远程桌面','remote','white'))}
 ${screenOption()}
 ${line('临时无人值守',m.unattended_seconds?'已开启，锁屏、断开或超时后撤销。':'默认关闭。仅在本次已核验的加密连接上，允许对方免确认发起一次远程桌面，最长 15 分钟。',m.unattended_seconds?btn('unattendedOff','立即撤销','stop','danger'):btn('unattendedAsk','临时开启','lock','white',0,!ready()||!l.encrypted||!!m.sharing))}
 </section>`;
 if(section==='account'){
   const a=m.account||{};
   content=`<section class="sheet">${rowTitle('自建账号','link')}
   ${line(a.user?esc(a.user):(a.busy?'正在请求服务器':'尚未登录'),a.user?a.origin:'登录是可选的。使用管理员提供的自建 HTTPS 账号服务。')}
   <p role="status">${esc(a.status||'登录不会跳过设备核验，也不授予远控或文件权限。')}</p>
   <div class="buttons">${a.user?btn('accountRefresh','验证登录','','white',0,a.busy)+btn('accountLogout','退出账号','','white',0,a.busy):btn('accountOpen','登录账号','link','primary',0,a.busy||locked)}</div>
   ${locked&&!a.user?'<p>请先断开设备，再输入账号密码。</p>':''}</section>`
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
   <p>用标签给设备分组。使用收藏只预填连接，不保存密码或自动授权远控。</p>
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
 ${lesson(1,'wifi','先连接两台设备',[
   '两端安装相同版本的连屿，在同一局域网打开应用。在其中一端进入「文件互传」，点「连接设备」，或在「设备簿」收藏常用设备的 IP 与中继 ID（仅预填，不保存密码或自动授权）。',
   '连接前将两端的「直连文件加密」设为一致。默认关闭时文件内容未加密，键鼠和文字仍受保护；仅在可信局域网使用。中继始终加密。',
   '未发现设备？确认两端可见，手动输入对方的局域网 IPv4。仍然连不上时，在未连接的电脑上点「连接修复」，确认后仅为连屿添加专用网络入站规则。',
   '两端核对三组验证码，全部一致且认识对方时，双方才确认。'
 ],btn('files','去连接设备','arrow','text'))}
 ${lesson(2,'send','发送文件、共享清单与会话聊天',[
   '在「文件互传」拖入文件或添加文件夹（暂存为 ZIP），点「发送」待对方确认；接收后可复制文件到剪贴板，同名自动另存。',
   '加密连接中可点「共享待发清单」供对方浏览；对方只能逐项申请取件，每项发送前仍须本机确认，也可随时撤回清单。',
   '配对后可用「会话聊天」发送单行消息，仅保留本次连接的最近 32 条，不写入剪贴板或磁盘。'
 ],btn('files','去文件互传','arrow','text'))}
 ${lesson(3,'clip','跨电脑复制粘贴',[
   '两台电脑均在「文件互传」开启共享剪贴板。仅本次会话生效，复制密码、验证码或私人文件前务必关闭。',
   '在 A 电脑选中文字或普通文件，按 <kbd>Ctrl + C</kbd>。等到 B 电脑接收完成。部分文件可能需在 B 电脑确认。正在发送时，请等待完成再复制下一批。',
   '将鼠标移到 B 电脑，点选目标文件夹或输入框，按 <kbd>Ctrl + V</kbd>。每批上限 1 GiB，超出或需复制文件夹请改用普通发送。'
 ],`<div class="lessonFoot"><small>${esc(clipLabel())}</small>${clipToggle()}</div>`)}
 ${lesson(4,'edge','一套键鼠，来回跨屏',[
   '打开「键鼠共享」，把对方屏幕拖到实际方向，或用旋转按钮切换八个方位。打开「边缘切换」开关，等待对方授权。',
   '指针移至本机靠近对方的屏幕边缘或角并略作停留；如出现控制窗口激活提示，按提示点击。沿相反方向从对方屏幕移回即可返回。',
   '只传键鼠，不传画面。按 <kbd>Esc</kbd> 或点「停止共享」结束；下次需重新授权。'
 ],btn('keys','设置屏幕位置','arrow','text'))}
 ${lesson(5,'phone','安卓手机当触控板',[
   '手机与电脑连接同一局域网。打开安卓端选择电脑，或手动输入电脑 IP；比对验证码后双方确认。',
   '在手机「遥控」选「看画面」或「仅键鼠」，电脑同意后触控。反过来，电脑点「远程桌面 → 查看手机」，手机本人可选仅投屏，或授权触控桌面和普通应用。请避免打开支付、密码和其他敏感页面。',
   '共享文字需双方开启剪贴板，并在手机上手动发送或复制。手机文件请通过「互传」单独发送。'
 ])}
 ${lesson(6,'mini','保留连接和传输',[
   '电脑端点「小组件」或关闭主窗口收起。小组件可查看进度和待确认请求，点「展开」回到主窗口。',
   '收起会结束你发起的远程桌面，但不会关闭共享给对方的主屏或剪贴板。请在小组件点「停止」结束远控。关闭小组件或点「退出」才是真正退出。',
   '安卓端按返回键退到后台。可从通知或桌面小组件重新打开；系统回收进程后需要重新连接。'
 ],btn('mini','试试小组件','mini','text'))}
 ${lesson(7,'remote','多屏远控、画质与直接输入',[
 '先连接两台电脑，被控端可在「远程桌面」选择要共享的屏幕；对方多屏时，远控端可在画面工具栏申请切换显示器，每次切换都须被控端重新确认。',
 '画面工具栏支持「省流 / 均衡 / 清晰」画质切换、常用快捷键，以及「直接输入」中文或符号到远程焦点窗口（不经过剪贴板）。',
 '单击画面聚焦，失焦即暂停输入；可放大画面，按 <kbd>Esc</kbd> 或离开本页结束控制。显示器关闭后需保持唤醒且已解锁；不要远程输入密码，也不要向陌生人授权。'
 ],btn('remote','打开远程桌面','arrow','text'))}
 ${lesson(8,'relay','跨网使用自建中继',[
 '同一局域网无需中继。无法直连时准备可访问的服务器，并打开「自建中继」查看部署命令。',
 '在「ID 连接」中填入相同的中继地址与实例密钥。一端点「等待邀请」，另一端用对方的设备 ID 和临时密码发起连接。密码仅在本次邀请有效，仍需核对验证码。',
 'ID 连接需中继 0.2.0 或更新版本。旧版选「兼容模式」，一端等待另一端发起，限一对设备。'
 ],btn('relay','自建中继','relay','text',0,!!m.link.phase))}
 </div>`
}
function widget(){
 const l=m.link,k=m.sharing,changes=[];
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
 if(m.mini){put('widget',widget());return}
 put('widget','');
 let nav=k=>btn(k,titles[k],k,tab===k?'on':'');
 put('nav',navigation.map(nav).join(''));
 $('nav').style.setProperty('--nav-index',navigation.indexOf(tab));
 $('nav').classList.toggle('hasSelection',!!$('nav').querySelector('.on'));
 put('sideSettings',btn('appearance','主题与动效','palette',tab==='settings'&&section==='look'?'on':'')+btn('settings','设置','settings',tab==='settings'&&section!=='look'?'on':''));
 put('deviceId',m.device_id?`<div class="myId"><span class="space">本机 ID ${btn('copyId','复制 ID','copy','icon labelOff')}</span><span id="myId" class="selectable">${esc(spaced(m.device_id))}</span></div>`:'');
 put('self',`<button data-op="settings"><span class="square">${i('pc')}</span><div class="grow">${text(m.config.name)}<small class="selectable">${esc(m.nics[0]?.ip||'本机')}</small></div></button>`);
 const helper=tab==='guide'?btn('back','返回','back','text'):btn('guide','使用教程','guide','text');
 put('header',`<h1>${titles[tab]}</h1><div class="buttons">${!m.link.phase?btn('repair','连接修复','wifi','text')+btn('relay','自建中继','relay','text'):''}${helper}${btn('mini','小组件','mini','white')}</div>`);
 const warn=m.listen_error||m.discovery_error;
 const k=m.sharing;
 const broadcasting=k?.side==='view'&&k.phase==='receiving';
 const bar=k&&k.phase!=='offer'&&!live(k)?`<div class="activebar space ${broadcasting?'broadcasting':''}"><span>${i(k.side==='view'?'remote':'keys')}　${shareTitle(k)}${broadcasting?' · '+esc(m.link.peer):''}${k.phase==='receiving'?' · Esc 停止':''}</span>${btn('stop','停止','stop','white tiny',k.id)}</div>`:'';
 const lease=m.unattended_seconds?`<div class="activebar space broadcasting"><span>${i('lock')}　临时无人值守 · ${esc(m.link.peer)} · 剩余约 ${Math.ceil(m.unattended_seconds/60)} 分钟</span>${btn('unattendedOff','立即撤销','stop','white tiny')}</div>`:'';
 const trustHint=!k&&!lease&&m.link.encrypted&&ready()&&trustHintSid===m.sid?`<div class="space trustHint"><span><b>允许这台设备下次免确认一次？</b><small>仅当前加密连接，最长 15 分钟。默认关闭。</small></span><div class="buttons">${btn('trustHintSkip','不用','','text tiny')}${btn('unattendedAsk','查看并确认','lock','white tiny')}</div></div>`:'';
 put('control',bar+lease+trustHint);
 put('hero',(warn?`<div class="alert">${esc(warn)}</div>`:'')+connectionFailure()+(tab==='files'?hero():''));
 const activeEl=document.activeElement;
 const keepFocus=activeEl&&['chatInput','directText','bookSearch','bookGroup'].includes(activeEl.id)?{id:activeEl.id,start:activeEl.selectionStart,end:activeEl.selectionEnd,dir:activeEl.selectionDirection}:null;
 const prevChat=$('page').querySelector('.chatList');
 const prevChatTop=prevChat?prevChat.scrollTop:null;
 const prevShelf=$('page').querySelector('.shelfList');
 const prevShelfTop=prevShelf?prevShelf.scrollTop:null;
 const keepViewer=tab==='remote'&&live(k)&&$('viewer')?.dataset.session===`${m.sid}-${k.id}`;
 if(keepViewer){
   syncViewerControls(k);
 }else{
   put('page',({files:filePage,keys:keyPage,remote:remotePage,book:bookPage,history:historyPage,settings,guide})[tab]());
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
 if(l.phase==='verify'){
   close=false;title='核对两台设备的验证码';key='verify'+m.sid+l.confirmed;
   body=`<p>${esc(l.peer)} · ${esc(l.addr)}</p><div class="code">${esc(l.code)}</div><p>请在另一端核对全部三组字符。不一致或不认识对方，请断开连接。</p>${l.encrypted?'<p class="badge">文件、键鼠和文字均加密</p>':'<div class="alert">'+clearWarning+'</div>'}`;
   actions=btn('quit','断开连接')+btn('confirm',l.confirmed?'等待对方确认':'一致，确认连接','check','primary',0,l.confirmed)
 }else if(l.phase==='dial'&&l.invite&&l.room){
   close=false;key='invitation'+m.sid;title='等待对方按 ID 连接';
   body=`<p>请通过可信渠道把下面两项私下告诉对方。使用同一台中继服务器和实例密钥，等待时间最长 120 秒。</p>
   <div class="inviteInfo">
    <div class="space"><span>本机 ID</span><b id="inviteId" class="selectable">${esc(spaced(l.room))}</b>${btn('copyId','复制 ID','copy','icon labelOff')}</div>
    <div class="space"><span>临时密码</span><b id="invitePin" class="selectable">${esc(l.invite)}</b>${btn('copyPin','复制密码','copy','icon labelOff')}</div>
   </div>
   <p>请勿公开或截图。仍须核对三组验证码；本次密码不授予远程控制权限。</p>`;
   actions=btn('quit','取消等待','','white')
 }else if(s?.phase==='offer'&&s.side==='view'){
   const reqScreen=m.link.extra?.view?.requested||'';
   close=false;
   title=reqScreen?'允许切换并共享此屏幕？':'允许查看屏幕并远程控制？';
   key='viewPermit'+m.sid+'-'+s.id+'-'+(reqScreen||screenLabel());
   body=reqScreen
     ?`<p><b>${esc(l.peer)}</b> · ${esc(l.addr)}</p><div class="risk"><b>请求切换的屏幕：${esc(reqScreen)}</b><p>切换共享屏幕需要针对新屏幕重新确认。对方只看到这一屏，但键盘可以操作当前获得焦点的应用。不要在共享时打开敏感窗口；可按 Esc 或点「停止」。</p></div><p>若不想共享该屏幕，请拒绝此次切换请求。</p>`
     :`<p><b>${esc(l.peer)}</b> · ${esc(l.addr)}</p><div class="risk"><b>共享的屏幕：${esc(screenLabel())}</b><p>对方只看到这一屏，但键盘可以操作当前获得焦点的应用。不要在共享时打开敏感窗口；可按 Esc 或点「停止」。</p></div><p>如果要换屏，请先拒绝，再到「远程桌面」选择。</p>`;
   actions=btn('deny','拒绝','','white',s.id)+btn('permit',reqScreen?'允许切换并共享':'允许本次远控','remote','riskButton',s.id,reqScreen?false:(!!m.screen_selection&&!selectedScreen()))
 }else if(s?.phase==='offer'){
   close=false;title='允许对方控制本机？';key='permit'+m.sid+'-'+s.id;
   body=`<p>${esc(l.peer)} 请求使用${s.side==='mobile'?'手机虚拟键鼠':s.side?.startsWith('edge-')?'边缘切换，反复跨屏':'键盘和鼠标'}操作这台电脑。</p><div class="alert">对方能操作文件和应用。仅信任对方时才允许，按 Esc 可随时终止。</div>`;
   actions=btn('deny','拒绝','','white',s.id)+btn('permit','允许本次控制','','primary',s.id)
 }else if(r?.phase==='wait'){
   close=false;title='收到 '+r.items.length+' 项文件';key='reply'+m.sid+'-'+r.id;
   body=`<p>来自 ${esc(l.peer)} · 共 ${sizes(r.total)}</p>${r.clipboard?'<div class="alert">本次剪贴板文件需要单独确认。请核对文件名及来源。</div>':''}${items(r.items)}<p>保存到 ${esc(m.config.dir)}，同名自动另存。请勿打开来源不明的文件。</p>`;
   actions=btn('decline','拒绝','','white',r.id)+btn('reply','接收全部','recv','primary',r.id)
 }else if(l.extra?.pick){
   const pick=l.extra.pick,item=m.queue?.[pick.slot];
   const label=item?item.name+' · '+sizes(item.size):'清单项目 #'+pick.slot;
   close=false;title='对方申请取件';key='pick'+m.sid+'-'+pick.id+'-'+pick.slot;
   body=`<p><b>${esc(l.peer)}</b> · ${esc(l.addr)}</p><div class="alert"><b>${esc(label)}</b><p>同意后仅发送这一项文件，并保留当前待发清单。若不再共享清单，请撤回共享清单。</p></div>`;
   actions=btn('denyFetch','拒绝','','white',pick.id)+btn('allowFetch','同意发送','send','primary',pick.id)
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
     <label>用户名<input id="accountUser" maxlength="64" autocomplete="off" spellcheck="false"></label>
     <label>密码<input id="accountPassword" type="password" maxlength="256" autocomplete="off" spellcheck="false"></label>`;
   actions=btn('close','取消','','white')+btn('accountLogin','登录','link','primary')
 }else if(panel==='udpOpen'&&!l.phase){
   title='配置 UDP 直连尝试';key='udp';
   body=`<p>双方都须显式配置 STUN 并使用加密中继配对，核对后才尝试 UDP。仅使用你获准使用的 STUN 服务；服务器会看到公网地址。不更改防火墙配置。</p>
    <label>STUN 公网 IPv4:端口<input id="udpStun" maxlength="21" value="${esc(m.udp_stun||'')}" placeholder="公网 IPv4:3478" autocomplete="off" spellcheck="false"></label><small>只在本次运行生效。请勿使用陌生服务。</small>`;
   actions=btn('close','取消')+btn('udpSet','启用尝试','wifi','primary')
 }else if(panel==='repair'&&!l.phase){
   const networks=m.net_candidates||[];
   title='局域网连接修复';key=JSON.stringify(['repair',m.sid,m.net_busy,m.net_report,m.nics,networks,m.listen_error,m.discovery_error,m.config.visible]);
   body=`<p>能看到对方，连接却失败？设备发现用 UDP，实际连接用 TCP。请在两台电脑上分别运行诊断。</p>
     ${networkSummary()}
     ${networks.length?`<div class="fixbox trustNetwork"><b>发现可设置的公用网络</b><label>选择手机所在的网络<select id="repairNetwork">${networks.map(n=>`<option value="${n.index}">${esc(n.name+' · '+n.alias+' · '+n.addresses.join(', '))}</option>`).join('')}</select></label>
      ${btn('trustNetworkOpen','设为专用并修复','wifi','white',0,m.net_busy||!m.config.visible)}</div>`:''}
     <p><b>放行需 Windows 管理员确认。</b>仅为当前程序添加专用网络、本地子网的 TCP / UDP 47830 入站规则；不关闭防火墙，不覆盖组织策略。</p>
     <p>移动或卸载连屿前可撤销所加规则。仍连不上时，请检查设备隔离、两端加密开关及对端设置，或使用自建中继。</p>`;
   actions=btn('undoRepair','撤销规则','','white',0,m.net_busy)+btn('applyRepair','仅放行连屿','wifi','primary',0,m.net_busy||!m.config.visible||!m.nics.length)
 }else if(panel==='trustNetwork'&&networkTarget&&!l.phase&&!m.net_busy){
   title='把这个网络设为专用？';key='trustNetwork'+networkTarget.fingerprint;
   body=`<p><b>${esc(networkTarget.name)}</b> · ${esc(networkTarget.alias)}<br>${esc(networkTarget.addresses.join(', '))}</p>
     <div class="risk"><b>仅在你信任的家庭或办公网络使用。</b><p>设为专用会套用 Windows 的专用网络规则，也可能让其他专用网络服务对同网设备可见。不要在酒店、访客或公共 Wi-Fi 上继续。</p></div>
     <p>确认后仅更改这一个网络，再为当前连屿放行本地子网。系统会要求管理员授权。撤销连屿规则不会把网络自动设回公用。</p>`;
   actions=btn('repairBack','返回','','white')+btn('trustNetwork','信任此网络并修复','wifi','riskButton')
 }else if(panel==='usbPhone'&&!l.phase){
   title='USB 控制手机';key='usbPhone';
   body=`<p>用数据线连接自己的安卓手机，开启 USB 调试，并在手机上确认信任这台电脑。此模式不需要连屿无障碍服务。</p>
     <p>选你从 <b>Genymobile/scrcpy</b> 官方下载并解压出的 <span class="selectable">scrcpy.exe</span>。它会打开独立控制窗口，只选择 USB 设备，不开启无线 ADB、不自动同步剪贴板。</p>
     <p class="selectable">https://github.com/Genymobile/scrcpy/releases</p>
     <small>仅连接一台 USB 手机；用完可关闭窗口和手机的 USB 调试。</small>`;
   actions=btn('close','取消')+btn('usbLaunch','选择 scrcpy 并开始','phone','primary')
 }else if(['manual','relay','legacy'].includes(panel)&&!l.phase){
   title=panel==='manual'?'手动连接':'自建中继';key=panel;
   body=`<div class="switch">${btn('manual','IP 直连','',panel==='manual'?'on':'')}${btn('relay','ID 连接','',panel==='relay'?'on':'')}${btn('legacy','兼容模式','',panel==='legacy'?'on':'')}</div>`;
   if(panel==='manual'){
    body+=`<label>对方的 IPv4 地址<input id="ip" value="${esc(bookPreset?.ip||'')}" placeholder="例如 192.168.1.23" maxlength="15" autocomplete="off" spellcheck="false"></label><p>可填局域网、网线、USB4 或已配置的虚拟网卡地址。同一局域网不需要中继。</p><b>本机地址</b>${m.nics.map(n=>`<p class="space"><span>${esc(n.route)}</span><b class="selectable">${esc(n.ip)}</b></p>`).join('')||'<p>暂无可用地址</p>'}`;
    actions=btn('dial','发起连接','link','primary')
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
      body+='<p>兼容 0.1.0 中继。两端填同一服务器和实例密钥，一端等待，另一端发起。不使用设备 ID 和临时密码，仍须核对验证码。</p>';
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
   if(!reduceQuery?.matches){
     motion=!motion;applyLook();savePreference('motion',motion?'yes':'no');render();
     document.querySelector('[data-op=motion]')?.focus({preventScroll:true});
     if(motion)enterPage()
   }return;
  // While a dialog is open the sidebar is inert and its text cannot be selected.
  case 'copyId':return copyText($('inviteId')?'inviteId':'myId');
  case 'copyPin':return copyText('invitePin');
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
   if(!m.link.phase&&typeof m.rtc_enabled==='boolean'&&(m.rtc_enabled||m.config.encrypted)){
     send('rtcToggle',{ok:!m.rtc_enabled});
   }return;
  case 'lanAutoToggle':
   if(!m.link.phase&&typeof m.lan_auto_direct==='boolean'&&(m.lan_auto_direct||m.config.visible)){
     send('lanAutoToggle',{ok:!m.lan_auto_direct});
   }return;
  case 'unattendedAsk':if(ready()&&m.link.encrypted&&!m.sharing)panel='unattendedAsk';break;
  case 'trustHintSkip':trustHintSid=-1;break;
  case 'unattendedOn':
    if(panel==='unattendedAsk'&&ready()&&m.link.encrypted&&!m.sharing){trustHintSid=-1;send('unattended',{ok:true})}
    panel='';break;
  case 'unattendedOff':send('unattended',{ok:false});panel='';break;
  case 'back':return go(beforeGuide);
  case 'encrypt':if(!m.link.phase)send('encrypt',{ok:!m.config.encrypted});break;
  case 'toggleClip':if(ready()){if(m.clip?.local)send('clip',{ok:false});else panel='clipboard'}break;
  case 'allowClip':if(panel==='clipboard'&&ready())send('clip',{ok:true});panel='';break;
  case 'close':panel='';bookDraft=bookPreset=null;break;
  case 'manual':case 'near':case 'relay':case 'legacy':case 'rename':bookPreset=null;panel=op;break;
  case 'repair':
    bookPreset=networkTarget=null;panel='repair';
    if(!m.link.phase&&!m.net_busy)send('diagnose');
    break;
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
  case 'direct':send('dial',{value:id});break;
  case 'dial':send('dial',{value:$('ip').value});break;
  case 'dialRelay':case 'waitRelay':send('relay',{value:$('server').value,extra:$('secret').value,ok:op==='dialRelay'});break;
  case 'saveName':send('rename',{value:$('name').value});panel='';break;
  case 'show':case 'hide':send('visible',{ok:op==='show'});break;
  case 'prev':return rotateScreen(-1);
  case 'next':return rotateScreen(1);
  case 'viewRequest':if(ready()&&!m.sharing)send('request',{value:m.link.mobile?'phone':'view'});break;
  case 'mini':if(remotePending(m.sharing))leaveView();send('mini');break;
  case 'stop':if(remotePending(m.sharing))leaveView();else send('stop',{id:+id});break;
  case 'phoneNav':{
   const k=m.sharing;
   if((id==='back'||id==='home')&&ready()&&tab==='remote'&&!leaving&&!m.mini&&
      !dialogKey&&document.hasFocus()&&!document.hidden&&live(k)&&k.side==='phone'&&k.touch&&
      $('viewer')?.classList.contains('loaded')&&$('displayFrame')?.naturalHeight){
      send('phoneNav',{id:k.id,value:id})
   }return
  }
  case 'fullscreen':{
   const viewer=$('viewer');if(!viewer)return;
   const full=viewer.classList.toggle('wide');
   const b=viewer.querySelector('[data-op=fullscreen]');
   b.innerHTML=i(full?'mini':'restore')+(full?'还原画面':'放大画面');b.title=b.ariaLabel=full?'还原画面':'放大画面';
   break
  }
  case 'viewScale':case 'viewTools':case 'viewStats':{
   const viewer=$('viewer'),img=$('displayFrame');
   if(!viewer||!img||!live(m?.sharing)||tab!=='remote'||leaving)return;
   const button=viewer.querySelector('[data-op='+op+']');
   if(!button)return;
   if(op==='viewScale'){
     img.blur();
     viewGeometry(img);
     const native=viewer.classList.toggle('nativePixels');
     button.textContent=native?'适应窗口':'1:1';
     button.setAttribute('aria-pressed',String(native));
   }else if(op==='viewTools'){
     const folded=viewer.classList.toggle('foldTools');
     button.textContent=folded?'展开工具':'收起工具';
     button.setAttribute('aria-pressed',String(folded));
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
  case 'edge':if(ready()&&!m.sharing)send('request',{value:'edge-'+side});break;
  case 'position':if(Object.hasOwn(opposite,id)&&!m.sharing){side=id;send('side',{value:side})}break;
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
 if(e.target.id==='remoteFps'){
   const k=m?.sharing,value=e.target.value;
   if(tab==='remote'&&!m.mini&&!leaving&&!dialogKey&&live(k)&&m.link.extra?.caps?.frame_rate
      &&frameRates.some(([rate])=>rate===value)){
     send('frameRate',{id:k.id,value});
   }
 }
 if(e.target.id==='remoteDisplay'){
   const k=m?.sharing,ex=m?.link?.extra;
   if(!live(k)||k.side!=='view'||!ex?.caps?.desktop||leaving)return;
   const slot=Number(e.target.value),list=ex.view?.displays||[];
   if(!Number.isInteger(slot)||slot<0||slot>=list.length||slot===ex.view?.current)return;
   releaseView();
   send('switchDisplay',{id:k.id,value:String(slot)});
   toast('已申请切换到「'+list[slot]+'」，等待对方确认')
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
    if(e.target.id==='ip')act('dial');if(e.target.id==='name')act('saveName');if(e.target.id==='accountPassword')act('accountLogin');if(e.target.id==='udpStun')act('udpSet');
    if(e.target.id==='chatInput'){e.preventDefault();act('sendChat')}
    if(e.target.id==='directText'){e.preventDefault();act('sendDirect')}
    if(e.target.id==='wakeMac'){e.preventDefault();act('bookWake',bookDraft?.id)}
 }
});
window.ipc.postMessage("ready");
