// 图片里的二维码：预览区块与图上的框（M22）。纯函数，不碰 Tauri。
import { esc } from './format.ts';
import type { QrCode } from './api/types.ts';

/** 只有 http(s) 才给“打开”：javascript:、file: 等一律只能复制（M22） */
export function qrOpenable(text: string): boolean {
  try {
    const p = new URL(text.trim()).protocol;
    return p === 'http:' || p === 'https:';
  } catch {
    return false;
  }
}

/** 解析 `WIFI:S:名称;T:WPA;P:密码;;`，值里的 `\;` `\:` `\\` 等转义还原 */
export function qrWifi(text: string): { ssid: string; password: string; type: string } | null {
  if (!/^WIFI:/i.test(text)) return null;
  const f: Record<string, string> = {};
  let key = '', val = '', inKey = true;
  const body = text.slice(5);
  for (let i = 0; i < body.length; i++) {
    const c = body[i];
    if (c === '\\' && i + 1 < body.length) { (inKey ? (key += body[++i]) : (val += body[++i])); continue; }
    if (inKey && c === ':') { inKey = false; continue; }
    if (!inKey && c === ';') { f[key] = val; key = val = ''; inKey = true; continue; }
    if (inKey && c === ';') { key = ''; continue; }
    if (inKey) key += c; else val += c;
  }
  return { ssid: f.S ?? '', password: f.P ?? '', type: f.T ?? '' };
}

const ICON = '<svg class="ic" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><rect x="2" y="2" width="5" height="5" rx="1"/><rect x="9" y="2" width="5" height="5" rx="1"/><rect x="2" y="9" width="5" height="5" rx="1"/><path d="M9.5 9.5h1.5v1.5M13.5 9.5v4h-4" stroke-linecap="round"/></svg>';
export const qrIcon = ICON;

type Icon = (n: 'open' | 'copy') => string;
const btn = (act: 'open' | 'copy', i: number, label: string, icon: Icon) => `<button class="btn sm" type="button" data-qr="${act}" data-i="${i}">${icon(act)}${label}</button>`;

/** 预览里的“二维码”区块：默认展开；内容完整折行，不截断 */
export function qrBlockHTML(codes: QrCode[], icon: Icon = () => ''): string {
  if (!codes.length) return '';
  const items = codes.map((c, i) => {
    const wifi = qrWifi(c.text);
    const no = codes.length > 1 ? i + 1 : ICON;
    const val = wifi
      ? `Wi‑Fi：${esc(wifi.ssid)}<small>${esc(!wifi.type || wifi.type.toLowerCase() === 'nopass' ? '无密码' : wifi.type)}${wifi.password ? ` · 密码 ${esc(wifi.password)}` : ''}</small>`
      : esc(c.text);
    // 有密码的 Wi‑Fi 只给“复制密码”；开放网络（没有密码）复制整段（与 main.ts 的点击处理一致）
    const acts = wifi?.password ? btn('copy', i, '复制密码', icon) : (qrOpenable(c.text) ? btn('open', i, '打开', icon) : '') + btn('copy', i, '复制', icon);
    return `<div class="qr-item" data-q="${i}"><span class="no">${no}</span><div class="val">${val}</div><div class="acts">${acts}</div></div>`;
  }).join('');
  return `<details class="qr-block" open><summary>二维码 <span class="muted">${codes.length} 个</span></summary>${items}</details>`;
}

/** 图上的框：按图片宽高的比例定位（x/y/w/h 为 0–1，左上角为原点） */
export function qrBoxesHTML(codes: QrCode[]): string {
  const pct = (n: number) => `${+(n * 100).toFixed(3)}%`;
  return codes.map((c, i) =>
    `<div class="qr-box" data-q="${i}" style="left:${pct(c.x)};top:${pct(c.y)};width:${pct(c.w)};height:${pct(c.h)}">${codes.length > 1 ? `<b>${i + 1}</b>` : ''}</div>`).join('');
}
