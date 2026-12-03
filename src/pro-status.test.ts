import { test } from 'node:test';
import assert from 'node:assert/strict';
import { deviceLine, proCard, proControls, proLine } from './pro-status.ts';

test('Pro 状态的状态行', () => {
  assert.equal(proLine({ state: 'trial', daysLeft: 9 }), '试用中，还剩 9 天');
  assert.equal(proLine({ state: 'licensed', email: 'a@b.com', major: 1, until: null }), '已授权给 a@b.com（1.x）');
  assert.equal(proLine({ state: 'licensed', email: 'a@b.com', major: null, until: null }), '已授权给 a@b.com（订阅）');
  assert.equal(proLine({ state: 'expired', reason: null }), '试用已结束');
  assert.equal(proLine({ state: 'expired', reason: '这个授权码只适用于 1.x' }), '这个授权码只适用于 1.x');
  assert.equal(proLine({ state: 'expired', reason: '授权已过期，联网后自动续期' }), '授权已过期，联网后自动续期');
  assert.equal(proLine({ state: 'unavailable' }), '');
});

test('没授权时显示输入框和购买入口，已授权时只显示停用', () => {
  const none = { activate: false, buy: false, off: false };
  assert.deepEqual(proControls({ state: 'trial', daysLeft: 3 }, true), { activate: true, buy: true, off: false });
  assert.deepEqual(proControls({ state: 'expired', reason: null }, true), { activate: true, buy: true, off: false });
  // 没有购买页：不显示购买入口
  assert.deepEqual(proControls({ state: 'expired', reason: null }, false), { activate: true, buy: false, off: false });
  assert.deepEqual(proControls({ state: 'licensed', email: 'a@b.com', major: 1, until: null }, true), { ...none, off: true });
  assert.deepEqual(proControls({ state: 'unavailable' }, true), none);
});

test('已绑定设备的激活日期按本地时区写', () => {
  process.env.TZ = 'Asia/Shanghai';
  assert.equal(deviceLine('2026-10-02T08:15:30Z'), '激活于 2026-10-02');
  // 北京时间已经是第二天
  assert.equal(deviceLine('2026-10-02T18:15:30Z'), '激活于 2026-10-03');
  assert.equal(deviceLine(''), '');
  assert.equal(deviceLine('不是时间'), '');
});

test('Pro 概览的授权卡片', () => {
  assert.deepEqual(proCard({ state: 'trial', daysLeft: 9 }, true),
    { tone: 'trial', title: '试用中 · 还剩 9 天', sub: '试用期内可以用全部 Pro 功能', buy: true, renew: false, code: true, manage: false });
  assert.deepEqual(proCard({ state: 'licensed', email: 'a@b.com', major: 1, until: null }, true),
    { tone: 'ok', title: '已授权 · 1.x', sub: 'a@b.com', buy: false, renew: false, code: false, manage: true });
  assert.equal(proCard({ state: 'licensed', email: 'a@b.com', major: null, until: null }, true).title, '已授权 · 订阅');
  assert.deepEqual(proCard({ state: 'expired', reason: null }, false),
    { tone: 'off', title: '试用已结束', sub: '激活后照常使用全部 Pro 功能', buy: false, renew: false, code: true, manage: false });
  // 存着的授权用不了：标题直接写原因
  assert.equal(proCard({ state: 'expired', reason: '授权已过期，联网后自动续期' }, true).title, '授权已过期，联网后自动续期');
});

test('订阅写付费到哪天，快到期、已到期时放续费', () => {
  process.env.TZ = 'Asia/Shanghai';
  const D = 86_400;
  const until = Date.parse('2026-12-31T08:00:00Z') / 1000;
  const sub = { state: 'licensed', email: 'a@b.com', major: null, until } as const;
  assert.equal(proLine(sub), '已授权给 a@b.com（订阅到 2026-12-31）');
  const card = (p: Parameters<typeof proCard>[0], now: number, canBuy = true) => proCard(p, canBuy, now * 1000);
  assert.deepEqual(card(sub, until - 8 * D),
    { tone: 'ok', title: '已授权 · 订阅到 2026-12-31', sub: 'a@b.com', buy: false, renew: false, code: false, manage: true });
  // 7 天以内、已过付费日（宽限期里凭证还有效）都放续费；没有购买页不放
  assert.equal(card(sub, until - 7 * D).renew, true);
  assert.equal(card(sub, until + D).renew, true);
  assert.equal(card(sub, until - D, false).renew, false);
  // 旧凭证不知道到期时间：照旧写“订阅”，不放续费；买断的不放
  assert.equal(card({ ...sub, until: null }, until).renew, false);
  assert.equal(card({ ...sub, major: 1, until: null }, until).renew, false);
  // 订阅到期被拒：授权码还留着，放续费、不再放购买；别的原因照旧放购买
  assert.deepEqual(card({ state: 'expired', reason: '订阅已到期' }, until),
    { tone: 'off', title: '订阅已到期', sub: '激活后照常使用全部 Pro 功能', buy: false, renew: true, code: true, manage: false });
  assert.equal(card({ state: 'expired', reason: '订阅已到期' }, until, false).renew, false);
  const revoked = card({ state: 'expired', reason: '这个授权码已停用' }, until);
  assert.equal(revoked.renew, false);
  assert.equal(revoked.buy, true);
});
