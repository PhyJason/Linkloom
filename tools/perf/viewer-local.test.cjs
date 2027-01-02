// Pure synthetic checks; no WebView or browser is launched.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const src = fs.readFileSync(path.resolve(__dirname, '../../ui/app.js'), 'utf8');
const begin = src.indexOf('class ViewerMeter');
const end = src.indexOf('// END VIEWER MEASUREMENT');
assert.ok(begin >= 0 && end > begin);
const { ViewerMeter, nativeFrameWidth } = vm.runInNewContext(
  src.slice(begin, end) + '\n({ViewerMeter,nativeFrameWidth})'
);
const meter = new ViewerMeter();
meter.reset(10);
assert.equal(meter.sample(10), null);
meter.record(2048);
meter.record(1024);
let sample = meter.sample(1010);
assert.equal(sample.fps, 2);
assert.equal(sample.kib, 3);
sample = meter.sample(2510);
assert.equal(sample.fps, 0);
assert.equal(sample.kib, 0);

meter.reset(0);
for(let i=0;i<20;i++)meter.record(1024,i*20);
meter.record(1024,500);
assert.equal(meter.sample(510).gap95,20);
meter.record(1024,560);
assert.equal(meter.sample(600).gap95,60);
meter.reset(601);
meter.record(1024,602);
assert.equal(meter.sample(603).gap95,undefined);

assert.equal(nativeFrameWidth(1280, 2), 640); // one CSS pixel covers two device pixels
assert.equal(nativeFrameWidth(1000, 1.25), 800);
assert.equal(nativeFrameWidth(1280, NaN), 1280);
assert.equal(nativeFrameWidth(1280, 0), 1280);
console.log('ViewerMeter and native-frame width passed (synthetic, no app launched)');

// Exercise the actual viewer handlers with a fake image; no browser or OS input.
const binding = src.indexOf('function bindViewer(){');
const bindingEnd = src.indexOf('const wantsFrame=', binding);
const geometry = src.indexOf('function framePoint(');
const geometryEnd = src.indexOf('function queuePoint(', geometry);
assert.ok(binding >= 0 && bindingEnd > binding && geometry >= 0 && geometryEnd > geometry);
let snapshot = true;
const events = [];
const img = {
  meter: null, isConnected: true, focus(){}, setPointerCapture(){}, addEventListener(){},
  getBoundingClientRect(){ return {left: 10, top: 10, width: 100, height: 100}; }
};
const nodes = { displayFrame: img, viewer: {classList: {contains(){return true;}}} };
vm.runInNewContext(src.slice(geometry, geometryEnd) + src.slice(binding, bindingEnd) + 'bindViewer()', {
  $: id => nodes[id], m: {sharing: {side: 'view'}},
  syncViewerControls(){}, focusLive(){return true;}, snapshotMode(){return snapshot;},
  ViewerMeter, performance: {now(){return 0;}}, releaseView(){}, lastPoint: 0,
  inputMsg: event => events.push(JSON.stringify(event)),
  queuePoint: () => events.push('point'),
  orderedInput: event => events.push(JSON.stringify(event))
});
const pointer = (clientX, clientY, button=0) => ({
  clientX, clientY, button, isPrimary: true, pointerId: 7, preventDefault(){}
});
img.onpointermove(pointer(20, 20));
img.onpointerdown(pointer(20, 20));
img.onpointermove(pointer(50, 50));
img.onpointerup(pointer(50, 50));
assert.deepEqual(events, []);
img.onpointerdown(pointer(60, 60, 2));
img.onpointerup(pointer(60, 60, 2));
assert.deepEqual(events.splice(0), ['{"click":{"x":32768,"y":32768,"button":"right"}}']);
img.onpointerdown(pointer(107, 107));
img.onpointerup(pointer(111, 111)); // outside image, below movement threshold
assert.deepEqual(events, []);
img.onpointerdown(pointer(60, 60));
img.onpointercancel();
img.onpointerup(pointer(60, 60));
assert.deepEqual(events, []);
snapshot = false;
img.onpointerdown(pointer(20, 20));
img.onpointermove(pointer(50, 50));
img.onpointerup(pointer(50, 50));
assert.deepEqual(events, ['point','{"mouse":{"button":"left","down":true}}','point','{"mouse":{"button":"left","down":false}}']);
console.log('Snapshot click, drag suppression and stream input passed (synthetic, no app launched)');


const gridStart = src.indexOf('let layoutSize=');
const gridEnd = src.indexOf('function keyPage',gridStart);
assert.ok(gridStart>=0 && gridEnd>gridStart);
for(const n of [3,5]){
  const m={link:{trusted:true,addr:'10.0.0.8',peer:'B'},peers:[{ip:'10.0.0.8',name:'B'},{ip:'10.0.0.9',name:'C'}]};
  const {layoutDiagram,layoutState,slotSide,swapCells} = vm.runInNewContext(
    src.slice(gridStart,gridEnd)+'({layoutDiagram,layoutState,slotSide,swapCells})',
    {m,ready:()=>true,i:()=>'',esc:String,side:'right',preference:(k,d)=>k==='screenGridSize'?String(n):d,positions:{right:['右']}}
  );
  const board=layoutState(), markup=layoutDiagram(board,false);
  const home=board.cells.indexOf('home'),remote=board.cells.indexOf(board.active);
  assert.equal((markup.match(/class="layoutCell/g)||[]).length,n*n);
  assert.equal(board.cells.filter(Boolean).length,3);
  assert.equal(slotSide(home,remote,n,'bottom'),'right');
  assert.ok(markup.includes('data-send-drop="true"'));
  const swapped=swapCells(board.cells,home,remote);
  assert.equal(slotSide(swapped.indexOf('home'),swapped.indexOf(board.active),n,'bottom'),'left');
  assert.equal(slotSide(home,home-n,n,'right'),'top');
  assert.equal(slotSide(home,home+n,n,'right'),'bottom');
  assert.equal(swapCells(board.cells,home,home),null);
}
console.log('3x3 / 5x5, three devices, and swapping the local screen passed (synthetic)');

const canvasFixture = {link:{trusted:true,addr:'10.0.0.2',peer:'Peer'},peers:[
  {name:'Peer',ip:'10.0.0.2'}, {name:'Third',ip:'10.0.0.3'}
]};
const canvas = vm.runInNewContext(src.slice(gridStart,gridEnd)+'({canvasBoard,canvasDirection,canvasDiagram})', {
  m:canvasFixture, ready:()=>true, i:()=>'', esc:String,
  preference:(key,fallback)=>key==='layout.free'
    ?JSON.stringify([['home',870,-700],['peer:10.0.0.2',850,-950],['peer:10.0.0.2',-500,500]]) : fallback
});
const board=canvas.canvasBoard();
assert.equal(board.points.size,3);
assert.equal(canvas.canvasDirection(board,'left'),'top');
const canvasHtml=canvas.canvasDiagram(false);
assert.ok(canvasHtml.includes('layoutCanvas')&&canvasHtml.includes('data-send-drop="true"'));
assert.equal((canvasHtml.match(/data-canvas-key/g)||[]).length,3);
console.log('free canvas persistence, relative direction and three devices passed (synthetic)');

const frameRateStart = src.indexOf('function frameRateValue(');
const frameRateEnd = src.indexOf('const snapshotMode',frameRateStart);
const {frameRateValue,videoBitrateValue} = vm.runInNewContext(src.slice(frameRateStart,frameRateEnd)+'({frameRateValue,videoBitrateValue})');
assert.equal(frameRateValue('120',{custom_frame_rate:true}),'120');
assert.equal(frameRateValue('73',{custom_frame_rate:true}),'73');
assert.equal(frameRateValue('  ',{}),'auto');
assert.equal(frameRateValue('60',{extended_frame_rate:true}),'60');
assert.equal(frameRateValue('15',{}),'15');
for(const value of ['121','-1','7.5','0','015','1e2','４５'])assert.equal(frameRateValue(value,{custom_frame_rate:true}),null);
assert.equal(frameRateValue('73',{extended_frame_rate:true}),null);
console.log('Custom FPS accepts arbitrary integer targets and respects legacy peer capabilities');

assert.equal(videoBitrateValue('12457'),'12457');
assert.equal(videoBitrateValue('1000'),'1000');
assert.equal(videoBitrateValue('50000'),'50000');
assert.equal(videoBitrateValue(''),'auto');
for(const value of ['999','01000','50001','7.5','1e4','+1500'])assert.equal(videoBitrateValue(value),null);
