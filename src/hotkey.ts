// 全局快捷键：Tauri 快捷键字符串 ↔ 结构 ↔ 显示标签，以及录制时按键事件 → 字符串。纯函数。
// 标签规则与 src-tauri/src/hotkey.rs 的 label 一致。
import type { PlatformInfo } from './api/types';

/** mod = Tauri 的 CommandOrControl（macOS ⌘、Windows Ctrl）；ctrl = 字面的 Control 键（macOS ⌃，Windows 上与 Ctrl 相同） */
export type Hotkey = { mod: boolean; ctrl: boolean; alt: boolean; shift: boolean; key: string };
/** 录制时用到的按键事件字段（ctrl / meta 分开：macOS 上 ⌃ 与 ⌘ 是两个键） */
export type ModEv = { keyCode?: number; isComposing?: boolean; repeat?: boolean; altGraph?: boolean; key: string; code: string; ctrl: boolean; meta: boolean; alt: boolean; shift: boolean };

const MOD = ['commandorcontrol', 'cmdorctrl', 'command', 'cmd', 'super'];
const CTRL = ['control', 'ctrl'];

/** 忽略大小写与空格；未知修饰词丢弃，最后一个非修饰 token 当键名。 */
export function parseHotkey(s: string): Hotkey {
  const h: Hotkey = { mod: false, ctrl: false, alt: false, shift: false, key: '' };
  for (const raw of s.split('+')) {
    const t = raw.trim().toLowerCase();
    if (MOD.includes(t)) h.mod = true;
    else if (CTRL.includes(t)) h.ctrl = true;
    else if (t === 'alt') h.alt = true;
    else if (t === 'shift') h.shift = true;
    else if (t) h.key = t.toUpperCase();
  }
  return h;
}

/** 固定顺序 CommandOrControl+Control+Alt+Shift+KEY，缺的修饰键省略。 */
export function hotkeyString(h: Hotkey): string {
  return [h.mod && 'CommandOrControl', h.ctrl && 'Control', h.alt && 'Alt', h.shift && 'Shift', h.key].filter(Boolean).join('+');
}

// 片段快捷键可以是连按两下修饰键（M25 规则 13）：存成 Double+Alt / Double+Command / Double+Control / Double+Shift
const DOUBLE = /^\s*double\s*\+\s*(alt|command|control|shift)\s*$/i;
const TAP_LABEL: Record<string, [string, string]> = { alt: ['⌥', 'Alt'], command: ['⌘', 'Win'], control: ['⌃', 'Ctrl'], shift: ['⇧', 'Shift'] };

export function isDoubleTap(s: string): boolean {
  return DOUBLE.test(s);
}

export function hotkeyLabel(s: string, os: PlatformInfo['os'], layout: Record<string, string> = {}): string {
  const d = DOUBLE.exec(s);
  if (d) {
    const k = TAP_LABEL[d[1].toLowerCase()][os === 'macos' ? 0 : 1];
    return `${k} ${k}`;
  }
  const h = parseHotkey(s), mac = os === 'macos';
  // Windows 上 Control 与 CommandOrControl 是同一个键，只显示一次
  return [h.mod && (mac ? '⌘' : 'Ctrl'), h.ctrl && (mac ? '⌃' : !h.mod && 'Ctrl'), h.alt && (mac ? '⌥' : 'Alt'), h.shift && 'Shift', KEY_LABEL[h.key] ?? layout[h.key] ?? h.key]
    .filter(Boolean)
    .join(' + ');
}

const KEY_LABEL: Record<string, string> = { SPACE: 'Space', UP: '↑', DOWN: '↓', LEFT: '←', RIGHT: '→' };
// 符号键存字符本身（全局快捷键插件认得 `、-、= 等），空格与方向键存键名
const CODE_KEY: Record<string, string> = {
  Backquote: '`', Minus: '-', Equal: '=', BracketLeft: '[', BracketRight: ']', Backslash: '\\', Semicolon: ';', Quote: "'",
  Comma: ',', Period: '.', Slash: '/', Space: 'Space', ArrowUp: 'Up', ArrowDown: 'Down', ArrowLeft: 'Left', ArrowRight: 'Right',
};

/** 用物理键位 code 而不是 key：Option 组合的死键 / 输入法字符（如 ç）不会混进来。 */
export function keyFromEvent(e: { key: string; code: string }): string | null {
  const m = /^(?:Key([A-Z])|Digit([0-9])|(F(?:[1-9]|1[0-9]|20)))$/.exec(e.code);
  return m ? (m[1] ?? m[2] ?? m[3]) : CODE_KEY[e.code] ?? null;
}

export function skipRecording(e: Pick<ModEv, 'key' | 'isComposing' | 'repeat' | 'keyCode' | 'altGraph'>): boolean {
  return !!(e.repeat || e.isComposing || e.altGraph || e.keyCode === 229 || e.key === 'Process');
}

// WebView2 的 keyCode 与 RegisterHotKey 使用的 VK 一致。法语 M 在美式分号位置，不能按 code 存。
const OEM: Record<number, string> = {
  186: ';', 187: '=', 188: ',', 189: '-', 190: '.', 191: '/', 192: '`',
  219: '[', 220: '\\', 221: ']', 222: "'",
};
function windowsKey(e: ModEv): string | null {
  const vk = e.keyCode!;
  if ((vk >= 65 && vk <= 90) || (vk >= 48 && vk <= 57)) return String.fromCharCode(vk);
  if (OEM[vk]) return OEM[vk];
  return /^(Space|Arrow|F\d)/.test(e.code) ? keyFromEvent(e) : null;
}

/** 必须带 ⌘ / Ctrl、⌃ 或 Alt，且主键是字母、数字、符号、空格、方向键或 F1–F20，否则不算一个可用的全局快捷键。
 *  macOS：⌘ → CommandOrControl，⌃ → Control（两个键，不能混）；Windows：Ctrl → CommandOrControl，Win 键不参与。 */
export function hotkeyFromEvent(e: ModEv, os: PlatformInfo['os']): string | null {
  if (skipRecording(e)) return null;
  const key = os === 'windows' && e.keyCode ? windowsKey(e) : keyFromEvent(e);
  const mac = os === 'macos';
  const mod = mac ? e.meta : e.ctrl, ctrl = mac && e.ctrl;
  return (mod || ctrl || e.alt) && key ? hotkeyString({ mod, ctrl, alt: e.alt, shift: e.shift, key }) : null;
}

/** hotkeyFromEvent 不接受时的提示：缺修饰键，或带了修饰键但主键不能用（如 Enter、Esc）。 */
export function hotkeyHint(e: ModEv, os: PlatformInfo['os']): string {
  const mac = os === 'macos';
  if (mac ? e.meta || e.ctrl || e.alt : e.ctrl || e.alt) return '这个键不能用作快捷键，请换成字母、数字、符号或功能键';
  return mac ? '至少需要包含 ⌘、⌃ 或 ⌥' : '至少需要包含 Ctrl 或 Alt';
}

/** 连按两下修饰键：第一下最多按住、松开到第二下最多隔多少毫秒。建议值，真机调；与 xpaste-platform 的 DOUBLE_TAP_* 一致 */
const TAP_HOLD_MS = 300, TAP_GAP_MS = 350;
/** 录制框里连按的进度：第一下按下或松开的修饰键与时刻 */
export type Tap = { key: string; up: boolean; t: number } | null;
export type TapEv = { down: boolean; key: string; ctrl: boolean; meta: boolean; alt: boolean; shift: boolean; repeat: boolean };

/** 按键事件 key → 存的修饰键名；Windows 不支持 Win 键 */
function tapKey(key: string, os: PlatformInfo['os']): string | null {
  return ({ Alt: 'Alt', Control: 'Control', Shift: 'Shift', Meta: os === 'macos' ? 'Command' : null } as Record<string, string | null>)[key] ?? null;
}

/** 片段快捷键录制框（M25 规则 13）：只按着一个修饰键按下 → 300 ms 内松开 → 350 ms 内再按下同一个，第二次按下时得到
 *  `Double+…`。中间按了别的键（含别的修饰键）、按得太久、间隔太长都作废；按住时的重复按下不改状态。 */
export function tapStep(st: Tap, e: TapEv, t: number, os: PlatformInfo['os']): [Tap, string | null] {
  const key = tapKey(e.key, os), n = [e.ctrl, e.meta, e.alt, e.shift].filter(Boolean).length;
  if (e.down) {
    if (e.repeat) return [st, null];
    if (!key || n !== 1) return [null, null];
    if (st?.key === key && st.up && t - st.t <= TAP_GAP_MS) return [null, `Double+${key}`];
    return [{ key, up: false, t }, null];
  }
  if (key && n === 0 && st?.key === key && !st.up && t - st.t <= TAP_HOLD_MS) return [{ key, up: true, t }, null];
  return [null, null];
}
