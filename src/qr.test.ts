import assert from 'node:assert/strict';
import { test } from 'node:test';
import { qrBlockHTML, qrBoxesHTML, qrOpenable, qrWifi } from './qr.ts';

test('只有 http(s) 能打开', () => {
  assert.equal(qrOpenable('https://mp.weixin.qq.com/s/x'), true);
  assert.equal(qrOpenable('javascript:alert(1)'), false);
  assert.equal(qrOpenable('file:///etc/passwd'), false);
  assert.equal(qrOpenable('报名编号 A-1'), false);
});
test('Wi‑Fi 码拆出名称与密码，处理转义', () => {
  assert.deepEqual(qrWifi('WIFI:S:Office-5G;T:WPA;P:a\\;b;;'), { ssid: 'Office-5G', password: 'a;b', type: 'WPA' });
  assert.equal(qrWifi('https://x'), null);
});
test('区块：一个码不编号，链接有打开，超长内容原样转义', () => {
  const long = 'x'.repeat(4000) + '<b>';
  const h = qrBlockHTML([{ text: long, x: 0, y: 0, w: 0.1, h: 0.1 }]);
  assert.ok(!h.includes('data-qr="open"') && h.includes('&lt;b&gt;') && !h.includes('class="no">1'));
  assert.ok(qrBlockHTML([{ text: 'https://a', x: 0, y: 0, w: 1, h: 1 }, { text: 'b', x: 0, y: 0, w: 1, h: 1 }]).includes('class="no">2'));
});
test('Wi‑Fi 只给复制密码；框带编号只在多码时', () => {
  const h = qrBlockHTML([{ text: 'WIFI:S:A;T:WPA;P:pw;;', x: 0, y: 0, w: 1, h: 1 }]);
  assert.ok(h.includes('复制密码') && h.includes('WPA · 密码 pw') && !h.includes('data-qr="open"'));
  // 开放网络：没有密码就只给“复制”（复制整段），类型 nopass 显示成“无密码”
  const open = qrBlockHTML([{ text: 'WIFI:S:Cafe;T:nopass;P:;;', x: 0, y: 0, w: 1, h: 1 }]);
  assert.ok(!open.includes('复制密码') && open.includes('>复制</button>') && open.includes('无密码') && !open.includes('nopass'));
  const none = qrBlockHTML([{ text: 'WIFI:S:Cafe;;', x: 0, y: 0, w: 1, h: 1 }]);
  assert.ok(!none.includes('复制密码') && none.includes('无密码'));
  const one = [{ text: 'a', x: 0.1, y: 0.2, w: 0.3, h: 0.4 }];
  assert.ok(qrBoxesHTML(one).includes('left:10%') && !qrBoxesHTML(one).includes('<b>'));
  assert.ok(qrBoxesHTML([...one, ...one]).includes('<b>2</b>'));
});
