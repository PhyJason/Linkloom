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
