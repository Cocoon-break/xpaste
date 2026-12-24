import { formatCount } from './format.ts';
import { english } from './locale.ts';
// 设置“Pro”标签的状态行、显示哪些控件、已绑定设备的一行。纯函数。
import type { Pro } from './api/line';

/** 本地时区的 YYYY-MM-DD */
function ymd(d: Date): string {
  const p = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

/** 授权种类：买断写适用的大版本，订阅写付费到哪天（不知道时只写“订阅”） */
function kindLabel(p: Extract<Pro, { state: 'licensed' }>): string {
  if (p.major !== null) return `${p.major}.x`;
  return p.until === null ? '订阅' : `订阅到 ${ymd(new Date(p.until * 1000))}`;
}

/** 订阅已到期被授权服务拒绝时的原因（`Rejection::Expired` 的文案）；这时授权码还留着，可以续费 */
const SUB_EXPIRED = '订阅已到期';
const RENEW_WINDOW_MS = 7 * 86_400_000;

/** 要不要放“续费”：订阅 7 天内到期或已过付费日（还在宽限期），或订阅已到期被拒（授权码还留着） */
function renewable(p: Pro, now: number): boolean {
  if (p.state === 'expired') return p.reason === SUB_EXPIRED;
  return p.state === 'licensed' && p.until !== null && p.until * 1000 - now <= RENEW_WINDOW_MS;
}

/** 状态行：试用剩余天数、授权给谁（买断写适用的大版本，订阅写付费到哪天）、试用已结束（存着的授权用不了时直接写原因）；不含晾衣绳的版本为空 */
export function proLine(p: Pro): string {
  switch (p.state) {
    case 'trial': return english ? formatCount('remaining', p.daysLeft) : `试用中，还剩 ${p.daysLeft} 天`;
    case 'licensed': return `已授权给 ${p.email}（${kindLabel(p)}）`;
    case 'expired': return p.reason ?? '试用已结束';
    default: return '';
  }
}

/** “Pro”标签里显示哪些：没授权时是授权码输入框和购买入口（没有购买页就不显示），已授权时只有“在这台设备上停用” */
export function proControls(p: Pro, canBuy: boolean): { activate: boolean; buy: boolean; off: boolean } {
  const open = p.state === 'trial' || p.state === 'expired';
  return { activate: open, buy: open && canBuy, off: p.state === 'licensed' };
}

/** “Pro”概览最上面的授权卡片：色点、标题、一行说明和放哪几个按钮（购买、续费没有购买页时不放；能续费时不再放购买） */
export function proCard(p: Pro, canBuy: boolean, now = Date.now()): { tone: 'ok' | 'trial' | 'off'; title: string; sub: string; buy: boolean; renew: boolean; code: boolean; manage: boolean } {
  const renew = canBuy && renewable(p, now);
  switch (p.state) {
    case 'licensed': return { tone: 'ok', title: `已授权 · ${kindLabel(p)}`, sub: p.email, buy: false, renew, code: false, manage: true };
    case 'trial': return { tone: 'trial', title: english ? formatCount('remaining', p.daysLeft) : `试用中 · 还剩 ${p.daysLeft} 天`, sub: '试用期内可以用全部 Pro 功能', buy: canBuy, renew, code: true, manage: false };
    default: return { tone: 'off', title: p.state === 'expired' ? p.reason ?? '试用已结束' : '', sub: '激活后照常使用全部 Pro 功能', buy: canBuy && !renew, renew, code: true, manage: false };
  }
}

/** 已绑定设备名字下面的一行：激活日期（本地时区）；时间读不出来为空 */
export function deviceLine(activatedAt: string): string {
  const d = new Date(activatedAt);
  if (Number.isNaN(d.getTime())) return '';
  return `激活于 ${ymd(d)}`;
}
