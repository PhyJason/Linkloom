// Offline synthetic comparison of the desktop renderer and a small motion/frame QA.
const assert = require('node:assert/strict');
const {execFileSync} = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const {chromium} = require(process.env.LINKLOOM_PLAYWRIGHT || 'playwright-core');
const root = path.resolve(__dirname, '../..');
const edge = process.env.EDGE_PATH || 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe';
const shots = process.env.LINKLOOM_QA_SHOTS;
const ref = process.argv[2] || 'HEAD';
const host = 'http://linkloom.localhost';
const read = (name, base) => base
  ? execFileSync('git', ['show', `${ref}:ui/${name}`], {cwd:root,encoding:'utf8'})
  : fs.readFileSync(path.join(root, 'ui', name), 'utf8');
const html = base => read('index.html', base)
  .replace('/*STYLE*/', () => read('style.css', base))
  .replace('<!--ILLUSTRATION-->', () => read('art.svg', base))
  .replace('/*APP*/', () => 'window.testIpc=[];window.ipc={postMessage(s){window.testIpc.push(s)}};'+read('app.js', base));
const files = Array.from({length:64}, (_,i) => ({name:`样本文件 ${i+1}.zip`, size:1024*1024}));
const total = files.length*files[0].size;
const job = id => ({id,items:files,total,done:0,start:Date.now()-2000,phase:'active'});
const fixture = {
  config:{name:'书房电脑',dir:'C:\\Samples',visible:true,encrypted:true,side:'right'},
  device_id:'547291638',mini:false,peers:[],sid:7,nics:[],screens:[],history:[],
  note:[0,''],clip:{},queue:[],sharing:null,outgoing:job(11),incoming:job(14),
  link:{phase:'ready',peer:'工作室',addr:'192.0.2.2',route:'直连',encrypted:true,
    extra:{caps:{chat:true,shelf:true,desktop:true,frame_rate:true},remote:files,
      messages:Array.from({length:32},(_,i)=>({mine:i%2===0,text:'合成会话样本 '+(i+1)}))}}
};
const shot = (page,name) => shots && page.screenshot({
  path:path.join(shots,name+'.png'),animations:'disabled',timeout:15000
});

async function bench(page, base) {
  return page.evaluate(({fixture,base}) => {
    const count=120, rounds=7, times=[];
    const updates=Array.from({length:count},(_,i)=>[
      [11, (i+1)*471859], [14, (i+1)*412527]
    ]);
    const snapshots=updates.map(([out,incoming])=>({
      ...fixture,outgoing:{...fixture.outgoing,done:out[1]},
      incoming:{...fixture.incoming,done:incoming[1]}
    }));
    for(let i=0;i<=rounds;i++){
      window.sync(structuredClone(fixture));
      const start=performance.now();
      for(let n=0;n<count;n++){
        if(base)window.sync(snapshots[n]);
        else window.syncProgress(fixture.sid,updates[n]);
      }
      const elapsed=performance.now()-start;
      if(i>0)times.push(elapsed/count)
    }
    return times.sort((a,b)=>a-b)[Math.floor(rounds/2)]
  },{fixture,base})
}

async function main(){
  if(shots)fs.mkdirSync(shots,{recursive:true});
  const browser=await chromium.launch({
    headless:true,executablePath:edge,
    args:['--disable-background-networking','--disable-extensions','--disable-sync','--no-first-run']
  });
  try{
    let jpeg=null,jpegTag='sample-1',cursorX=42000,frameRequests=0,jpegBodies=0;
    const errors=[];
    async function open(base){
      const page=await browser.newPage({viewport:{width:1120,height:746},offline:true,reducedMotion:'reduce'});
      page.on('pageerror', e=>errors.push(e.message));
      const markup=html(base);
      await page.route('**/*',route=>{
        const url=route.request().url();
        if(url===host+'/')return route.fulfill({contentType:'text/html; charset=utf-8',body:markup});
        if(url===host+'/frame/7/88'&&jpeg){
          frameRequests++;
          const headers={
            'Cache-Control':'no-store','X-Linkloom-Jpeg':jpegTag,
            'X-Linkloom-X':String(cursorX),'X-Linkloom-Y':'31000'
          };
          if(route.request().headers()['x-linkloom-jpeg']===jpegTag){
            return route.fulfill({status:204,headers})
          }
          jpegBodies++;
          return route.fulfill({contentType:'image/jpeg',body:jpeg,headers})
        }
        return route.abort()
      });
      await page.goto(host+'/');
      return page
    }
    const baseline=await open(true), current=await open(false);
    const baseMs=await bench(baseline,true);
    const updatedMs=await bench(current,false);
    await baseline.close();
    const counters=await current.evaluate(fixture=>{
      const snapshot=structuredClone(fixture);
      window.sync(snapshot);
      const page=document.querySelector('#page'), send=document.querySelector('#sendMeter');
      const chat=document.querySelector('#chatInput'),list=document.querySelector('.shelfList');
      list.scrollTop=37;const scroll=list.scrollTop;
      chat.focus();chat.value='测试草稿';chat.setSelectionRange(1,3);
      window.syncProgress(7,[[11,fixture.outgoing.total/2],[14,fixture.incoming.total/4]]);
      window.syncProgress(6,[[11,0],[14,0]]);
      window.syncProgress(7,[[99,0],[98,0]]);
      const progress=id=>document.querySelector('#'+id+' [role=progressbar]').getAttribute('aria-valuenow');
      return {send:progress('sendMeter'),receive:progress('receiveMeter'),
        intact:page.contains(list)&&page.contains(send)&&list.scrollTop===scroll&&
          document.activeElement===chat&&chat.value==='测试草稿'&&chat.selectionStart===1&&chat.selectionEnd===3}
    },fixture);
    assert.deepEqual(counters,{send:'50',receive:'25',intact:true});
    await current.emulateMedia({reducedMotion:'no-preference'});
    await current.locator('html[data-motion=yes]').waitFor({state:'attached'});
    const motion=await current.evaluate(()=>{
      go('keys'); return document.querySelector('#page').getAnimations({subtree:true}).some(a=>a.playState==='running')
    });
    assert.equal(motion,true);
    await current.evaluate(()=>drag(true));
    assert.equal(await current.locator('.dropCard').isVisible(),true);
    await shot(current,'drop');
    await current.evaluate(()=>{drag(false);go('files')});
    await shot(current,'transfers');
    await current.evaluate(()=>{act('appearance');act('theme','night');go('files')});
    await current.setViewportSize({width:820,height:580});
    await shot(current,'transfers-dark-narrow');
    await current.emulateMedia({reducedMotion:'reduce'});
    await current.locator('html[data-motion=no]').waitFor({state:'attached'});
    assert.equal(await current.evaluate(()=>{go('keys');return document.querySelector('#page').getAnimations({subtree:true}).length}),0);
    const picture=async color=>Buffer.from(await current.evaluate(async color=>{
      const c=document.createElement('canvas');c.width=160;c.height=90;
      const ctx=c.getContext('2d');ctx.fillStyle=color;ctx.fillRect(0,0,160,90);
      const img=await new Promise(resolve=>c.toBlob(resolve,'image/jpeg',.89));
      return [...new Uint8Array(await img.arrayBuffer())]
    },color));
    jpeg=await picture('#318ec9');
    await current.evaluate(fixture=>{
      const snapshot=structuredClone(fixture);
      snapshot.sharing={id:88,phase:'sending',side:'view',touch:false};
      window.sync(snapshot);
      for(let i=0;i<5;i++)window.frame(7,88)
    },fixture);
    const frame=current.locator('#viewer.loaded #displayFrame');
    await frame.waitFor({state:'visible'});
    assert.equal(await frame.evaluate(img=>img.naturalWidth),160);
    assert.equal(frameRequests,1);
    const frameRateOps=()=>current.evaluate(()=>window.testIpc.filter(s=>s.startsWith('{'))
      .map(s=>JSON.parse(s)).filter(x=>x.op==='frameRate'));
    const rate=current.locator('#remoteFps');
    assert.equal(await rate.inputValue(),'auto');
    assert.deepEqual(await rate.locator('option').evaluateAll(options=>options.map(x=>x.value)),['auto','5','10','15']);
    await rate.selectOption('10');
    assert.deepEqual(await frameRateOps(),[{op:'frameRate',sid:7,id:88,value:'10'}]);
    assert.equal(await current.evaluate(fixture=>{
      const img=document.querySelector('#displayFrame'),src=img.src,select=document.querySelector('#remoteFps');
      const snapshot=structuredClone(fixture);
      snapshot.sharing={id:88,phase:'sending',side:'view',touch:false};
      snapshot.link.extra.view={frame_rate:'10',quality:'balanced'};
      window.sync(snapshot);
      return img===document.querySelector('#displayFrame')&&img.src===src&&
        select===document.querySelector('#remoteFps')&&select.value==='10';
    },fixture),true);
    await shot(current,'viewer-dark-narrow');
    cursorX=18000;
    const repeated=await current.evaluate(async()=>{
      const img=document.querySelector('#displayFrame'),cursor=document.querySelector('#cursor');
      const src=img.src,left=cursor.style.left;
      await window.frame(7,88);
      return img.src===src&&cursor.style.left!==left
    });
    assert.equal(repeated,true);
    assert.equal(jpegBodies,1);
    jpeg=await picture('#49b489');
    jpegTag='sample-2';
    const changed=await current.evaluate(()=>new Promise((resolve,reject)=>{
      const img=document.querySelector('#displayFrame'),src=img.src;
      const deadline=setTimeout(()=>reject(new Error('changed JPEG not decoded')),3000);
      img.addEventListener('load',()=>{clearTimeout(deadline);resolve(img.src!==src)},{once:true});
      window.frame(7,88)
    }));
    assert.equal(changed,true);
    assert.equal(jpegBodies,2);
    await current.evaluate(fixture=>{window.sync(fixture);window.frame(7,88)},fixture);
    assert.equal(await current.locator('#viewer').count(),0);
    assert.equal(frameRequests,3);
    for(const supportsRate of [true,false]){
      await current.evaluate(({fixture,supportsRate})=>{
        const snapshot=structuredClone(fixture);
        snapshot.sid=17;
        snapshot.sharing={id:89,phase:'sending',side:'phone',touch:true};
        snapshot.link.mobile=true;
        snapshot.link.extra.caps={frame_rate:supportsRate};
        window.sync(snapshot);
      },{fixture,supportsRate});
      if(supportsRate){
        assert.equal(await rate.inputValue(),'auto');
        await rate.selectOption('15');
        assert.deepEqual((await frameRateOps()).at(-1),{op:'frameRate',sid:17,id:89,value:'15'});
        assert.equal(await current.locator('.viewerTop').evaluate(el=>el.scrollWidth<=el.clientWidth+2),true);
      }else{
        assert.equal(await rate.count(),0);
        assert.equal((await frameRateOps()).length,2);
      }
    }
    await current.evaluate(fixture=>{
      const snapshot=structuredClone(fixture);
      snapshot.link={phase:''};
      snapshot.incoming=snapshot.outgoing=null;
      snapshot.book={entries:[
        {id:1,alias:'书房主机',tag:'家里',target:{kind:'lan',ip:'192.168.1.19'}},
        {id:2,alias:'工作站',tag:'工作室',target:{kind:'relay',device_id:'876543219',server:'example.com:47831'}},
        {id:3,alias:'笔记本',tag:'家里',target:{kind:'lan',ip:'192.168.1.20'}},
        {id:4,alias:'备用',tag:'',target:{kind:'lan',ip:'192.168.1.21'}}
      ]};
      window.sync(snapshot);go('book')
    },fixture);
    assert.equal(await current.locator('.bookGroup:visible').count(),3);
    await current.locator('#bookGroup').selectOption('g:家里');
    assert.equal(await current.locator('.bookRow:visible').count(),2);
    await current.locator('#bookSearch').fill('笔记本');
    assert.equal(await current.locator('.bookRow:visible').count(),1);
    await current.locator('#bookSearch').fill('876543219');
    assert.equal(await current.locator('#bookNoMatch').isVisible(),true);
    await current.locator('#bookSearch').fill('');
    await shot(current,'groups-dark-narrow');
    await current.locator('[data-op=bookWakeOpen][data-id="1"]').click();
    await current.locator('#wakeMac').fill('bad');
    await current.locator('[data-op=bookWake]').click();
    assert.equal(await current.evaluate(()=>window.testIpc.some(raw=>raw.includes('"bookWake"'))),false);
    await current.locator('#wakeMac').fill('02:11:22:33:44:55');
    await shot(current,'wake-dialog');
    await current.locator('[data-op=bookWake]').click();
    const wake=await current.evaluate(()=>JSON.parse(window.testIpc.at(-1)));
    assert.deepEqual(wake,{op:'bookWake',sid:7,id:1,value:'02:11:22:33:44:55'});
    await current.locator('#bookGroup').selectOption('g:工作室');
    assert.equal(await current.locator('.bookRow:visible [data-op=bookWakeOpen]').count(),0);
    const testIn=op=>current.evaluate(op=>window.testIpc.slice(1).map(s=>JSON.parse(s)).filter(a=>a.op===op),op);
    const hash='F'.repeat(64);
    await current.evaluate(({fixture,hash})=>{
      window.sync({...fixture,sid:8,link:{phase:''},incoming:null,outgoing:null,net_busy:false,
        nics:[{route:'局域网',ip:'192.168.1.55'}],net_candidates:[
          {index:25,name:'家庭 Wi-Fi',alias:'无线局域网',addresses:['192.168.1.55'],fingerprint:hash}
        ]})
    },{fixture,hash});
    await current.locator('[data-op=repair]').first().click();
    assert.equal((await testIn('diagnose')).length,1);
    await current.locator('[data-op=trustNetworkOpen]').click();
    assert.match(await current.locator('#modal').innerText(),/家庭 Wi-Fi/);
    assert.equal((await testIn('trustNetwork')).length,0);
    await shot(current,'trust-network');
    await current.locator('[data-op=trustNetwork]').click();
    assert.deepEqual(await testIn('trustNetwork'),[{op:'trustNetwork',sid:8,id:25,value:hash}]);
    await current.locator('[data-op=close]').first().click();
    await current.locator('#nav [data-op=remote]').click();
    await current.locator('[data-op=usbPhone]').click();
    assert.match(await current.locator('#modal').innerText(),/不需要连屿无障碍服务/);
    await current.locator('[data-op=usbLaunch]').click();
    assert.deepEqual(await testIn('usbPhone'),[{op:'usbPhone',sid:8}]);
    await current.evaluate(fixture=>window.sync({...fixture,sid:9}),fixture);
    assert.equal(await current.locator('.trustHint').isVisible(),true);
    assert.equal((await testIn('unattended')).length,0);
    await current.locator('.trustHint [data-op=unattendedAsk]').click();
    assert.match(await current.locator('#modal').innerText(),/最长 15 分钟/);
    await current.locator('[data-op=unattendedOn]').click();
    assert.deepEqual(await testIn('unattended'),[{op:'unattended',sid:9,ok:true}]);
    assert.equal(await current.locator('.trustHint').count(),0);
    assert.deepEqual(errors,[]);
    const bytesA=Buffer.byteLength(`window.sync(${JSON.stringify(fixture)})`);
    const bytesB=Buffer.byteLength('window.syncProgress(7,[[11,33554432],[14,16777216]])');
    console.log(JSON.stringify({ref,batch:'120 ticks, median of 7 batches (JS/DOM only)',
      baseMs,updatedMs,speedup:baseMs/updatedMs,bytesA,bytesB,
      frameRequests,jpegBodies,
      checks:'meter/focus/scroll, motion, bounded JPEG, FPS selection on desktop and phone, legacy fallback, stop, groups, WoL, selected private-network confirmation, USB action, optional one-session approval'},null,2));
  }finally{await browser.close()}
}
main().catch(e=>{console.error(e);process.exitCode=1});
