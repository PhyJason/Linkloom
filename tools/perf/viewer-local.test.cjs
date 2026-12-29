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
