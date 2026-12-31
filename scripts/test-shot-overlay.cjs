// 需要 Playwright 与 WebKit。项目根目录运行 node scripts/test-shot-overlay.cjs。
// 只替换 IPC，真实遮罩页面使用合成像素，不读取屏幕和剪切板。
const assert = require('node:assert/strict');
const { webkit } = require('playwright');

const api = `
const pause = name => new Promise(resolve => window[name] = resolve);
const fallback = location.search.includes('fallback');
window.reads = [];
window.onBegin = null;
export function onShotBegin(cb) {
  window.onBegin = generation => cb({
    generation, index:0, pixels:[2000,1400], scale:2, native:!fallback, rects:[],
    cursor:[500,350], mode:'shot', saveCopy:true
  });
  setTimeout(() => window.onBegin(1));
}
export const onShotClaim = cb => window.claim = cb;
export const onShotEnd = cb => window.end = cb;
export const shotAlive = async () => true;
export const shotReady = async gen => { window.ready = gen; return true; };
export const shotCancel = async gen => { window.cancelled = gen; };
export const shotDismiss = async gen => {
  window.dismissed = [gen, getComputedStyle(document.querySelector('#ov')).opacity];
};
export async function shotFrame(gen, [w,h], rect) {
  window.reads.push([w,h]);
  if (!rect && !location.search.includes('immediate')) await pause('resume');
  const small = rect && rect[2] > w;
  if (small && location.search.includes('delay')) {
    (window.positions ??= []).push(rect[0]);
    if (window.positions.length === 1) await pause('resume');
  }
  const rgba = new Uint8ClampedArray(w*h*4);
  new Uint32Array(rgba.buffer).fill(small ? 0xff503cff : 0xff503c14);
  return {w,h,rgba};
}
export async function shotFinish(bytes,gen,action) {
  window.sent = gen;
  if (location.search.includes('hang')) await pause('resume');
  const img = await createImageBitmap(new Blob([bytes],{type:'image/png'}));
  const canvas = document.createElement('canvas');
  canvas.width = img.width; canvas.height = img.height;
  const ctx = canvas.getContext('2d');
  ctx.drawImage(img,0,0);
  window.output = [img.width,img.height,...ctx.getImageData(200,200,1,1).data];
  return { action, copied:true };
}
export const shotClaim = async () => {}, shotQr = async () => [], onShotTranslateDelta = () => {},
  shotCopyText = null, shotEngines = null, shotEditCard = null, shotEditClip = null, shotLongStart = null,
  shotTyping = null, shotTranslateAgain = null, recStart = null;
`;

async function check(browser, url) {
  const p = await browser.newPage({ viewport: { width: 1000, height: 700 }, deviceScaleFactor: 2 });
  p.setDefaultTimeout(4000);
  const errors = [];
  p.on('pageerror', e => { if (errors.length < 5) errors.push(e.message); });
  const mock = body => route => route.fulfill({ contentType: 'application/javascript', body });
  await p.route('**/src/api/shot.ts*', mock(api));
  await p.route('**/src/api/log.ts*', mock('export const info=async()=>{},error=info,attachConsole=info;'));
  const drag = async (x,y,a,b) => {
    await p.mouse.move(x,y); await p.mouse.down(); await p.mouse.move(a,b); await p.mouse.up();
  };
  const start = async query => {
    await p.goto(url + '?' + query);
    await p.waitForFunction(() => window.ready === 1);
    await drag(100,100,500,400);
  };
  const key = k => p.keyboard.press(k);
  await start('pattern');
  await key('5');
  await drag(150,150,300,300);
  await p.waitForFunction(() => document.querySelector('#ink').getContext('2d').getImageData(400,400,1,1).data[0] === 255);
  await p.evaluate(() => { document.querySelector('#ink').getContext('2d').createPattern = () => null; });
  await drag(120,320,350,330);
  await key('Enter');
  await p.waitForFunction(() => document.querySelector('#ov').dataset.phase === 'selected');
  assert.equal(await p.evaluate(() => window.sent), undefined, '重绘失败必须拦截导出');
  assert.equal(await p.evaluate(() => document.querySelector('#ink').getContext('2d').getImageData(400,400,1,1).data[3]), 255);
  await p.evaluate(() => {
    const ctx = document.querySelector('#ink').getContext('2d');
    delete ctx.createPattern;
    ctx.stroke = () => { throw new Error('injected'); };
  });
  await key('Enter');
  await p.waitForFunction(() => document.querySelector('#ov').dataset.phase === 'selected');
  assert.equal(await p.evaluate(() => window.sent), undefined);
  assert.equal(await p.evaluate(() => document.querySelector('#ink').getContext('2d').getImageData(400,400,1,1).data[3]), 255);
  await p.evaluate(() => { delete document.querySelector('#ink').getContext('2d').stroke; });
  await key('Enter');
  await p.waitForFunction(() => window.dismissed);
  assert.deepEqual(await p.evaluate(() => window.output), [800,600,255,60,80,255]);
  assert.deepEqual(await p.evaluate(() => window.dismissed), [1,'0']);

  await start('hang');
  await key('Enter');
  await p.waitForFunction(() => window.resume);
  await key('Escape');
  await p.waitForFunction(() => window.cancelled === 1);
  await p.evaluate(() => { window.onBegin(2); window.resume(); });
  await p.waitForFunction(() => window.output);
  assert.equal(await p.locator('#ov').getAttribute('data-phase'), 'idle');
  assert.equal(await p.evaluate(() => window.dismissed), undefined);

  await start('delay');
  await key('5');
  await drag(150,200,300,200);
  await p.waitForFunction(() => window.resume);
  for (let i = 0; i < 20; i++) await key('ArrowRight');
  await key('Enter');
  assert.deepEqual(await p.evaluate(() => window.positions), [200]);
  await p.evaluate(() => window.resume());
  await p.waitForFunction(() => window.output);
  assert.deepEqual(await p.evaluate(() => window.positions), [200,240]);
  assert.deepEqual(await p.evaluate(() => window.output), [800,600,255,60,80,255]);

  await p.waitForFunction(() => window.dismissed);
  await start('fallback&immediate');
  await key('Enter');
  await p.waitForFunction(() => window.output);
  assert.deepEqual(await p.evaluate(() => window.output), [800,600,20,60,80,255]);
  await p.waitForFunction(() => document.querySelector('#ov').hidden);
  assert.equal(await p.evaluate(() => window.dismissed), undefined);

  await start('hang&timeout');
  await p.evaluate(() => {
    const timeout = window.setTimeout.bind(window);
    window.setTimeout = (fn, ms, ...args) => timeout(fn, ms === 30_000 ? 300 : ms, ...args);
  });
  await key('Enter');
  await p.waitForFunction(() => window.resume);
  await p.waitForFunction(() => window.cancelled === 1);

  for (const event of ['end','peer']) {
    await p.goto(url + '?fallback&' + event);
    await p.waitForFunction(() => window.resume);
    await p.evaluate(e => {
      if (e === 'end') window.end(1);
      else window.claim({ generation:1, index:1, state:'done' });
      window.resume();
    }, event);
    await p.waitForTimeout(200);
    assert.deepEqual(await p.evaluate(() => [window.ready ?? null, document.querySelector('#frozen').width]), [null,0]);
  }
  assert.deepEqual(errors, []);
  console.log('遮罩故障注入测试通过');
}

(async () => {
  const { createServer } = await import('vite');
  const server = await createServer({ server:{ host:'127.0.0.1', port:0 }, logLevel:'silent' });
  let browser;
  try {
    await server.listen();
    browser = await webkit.launch();
    await check(browser, server.resolvedUrls.local[0] + 'shot.html');
  } finally {
    await browser?.close();
    await server.close();
  }
})().catch(e => { console.error(e); process.exitCode = 1; });
