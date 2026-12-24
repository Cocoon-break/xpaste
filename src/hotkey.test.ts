import { test } from 'node:test';
import assert from 'node:assert/strict';
import { hotkeyFromEvent, hotkeyHint, hotkeyLabel, hotkeyString, isDoubleTap, parseHotkey, tapStep, type ModEv, type Tap, type TapEv } from './hotkey.ts';

test('默认快捷键的标签', () => {
  assert.equal(hotkeyLabel('CommandOrControl+Shift+V', 'macos'), '⌘ + Shift + V');
  assert.equal(hotkeyLabel('CommandOrControl+Shift+V', 'windows'), 'Ctrl + Shift + V');
  assert.equal(hotkeyLabel('CommandOrControl+Alt+C', 'macos'), '⌘ + ⌥ + C');
});
test('macOS 的 Control 是独立修饰键：标签 ⌃，Windows 上与 Ctrl 合并', () => {
  assert.equal(hotkeyLabel('Control+Z', 'macos'), '⌃ + Z');
  assert.equal(hotkeyLabel('CommandOrControl+Control+Z', 'macos'), '⌘ + ⌃ + Z');
  assert.equal(hotkeyLabel('Control+Z', 'windows'), 'Ctrl + Z');
  assert.equal(hotkeyLabel('CommandOrControl+Control+Z', 'windows'), 'Ctrl + Z');
  assert.equal(hotkeyString(parseHotkey('ctrl+z')), 'Control+Z');
  assert.equal(hotkeyString(parseHotkey('command+control+alt+z')), 'CommandOrControl+Control+Alt+Z');
});
test('字符串与结构往返，修饰键顺序固定', () => {
  assert.equal(hotkeyString(parseHotkey('shift+alt+CommandOrControl+c')), 'CommandOrControl+Alt+Shift+C');
  assert.equal(hotkeyString({ mod: false, ctrl: false, alt: true, shift: false, key: 'F2' }), 'Alt+F2');
});
test('hotkeyFromEvent_rejects_without_mod_or_alt_and_special_keys', () => {
  const ev = (o: Partial<ModEv>): ModEv => ({ key: '', code: '', ctrl: false, meta: false, alt: false, shift: false, ...o });
  assert.equal(hotkeyFromEvent(ev({ key: 'C', code: 'KeyC', shift: true }), 'macos'), null);           // 只有 Shift
  assert.equal(hotkeyFromEvent(ev({ key: 'Meta', code: 'MetaLeft', meta: true }), 'macos'), null);     // 只有修饰键
  assert.equal(hotkeyFromEvent(ev({ key: 'Enter', code: 'Enter', meta: true }), 'macos'), null);       // 特殊键
  assert.equal(hotkeyFromEvent(ev({ key: 'ç', code: 'KeyC', meta: true, alt: true }), 'macos'), 'CommandOrControl+Alt+C'); // 用 code 不用 key
  assert.equal(hotkeyFromEvent(ev({ key: 'F3', code: 'F3', alt: true }), 'macos'), 'Alt+F3');
});
test('录制时按平台区分 Control 与 Command', () => {
  const ev = (o: Partial<ModEv>): ModEv => ({ key: '', code: '', ctrl: false, meta: false, alt: false, shift: false, ...o });
  // macOS：⌃ Z 不能变成 ⌘ Z（否则会抢走系统撤销）
  assert.equal(hotkeyFromEvent(ev({ key: 'z', code: 'KeyZ', ctrl: true }), 'macos'), 'Control+Z');
  assert.equal(hotkeyFromEvent(ev({ key: 'z', code: 'KeyZ', meta: true }), 'macos'), 'CommandOrControl+Z');
  assert.equal(hotkeyFromEvent(ev({ key: 'z', code: 'KeyZ', ctrl: true, meta: true, shift: true }), 'macos'), 'CommandOrControl+Control+Shift+Z');
  // Windows：Ctrl 就是 Mod；Win 键不参与
  assert.equal(hotkeyFromEvent(ev({ key: 'z', code: 'KeyZ', ctrl: true }), 'windows'), 'CommandOrControl+Z');
  assert.equal(hotkeyFromEvent(ev({ key: 'z', code: 'KeyZ', meta: true }), 'windows'), null);
});
test('⌘ 加符号、空格、方向键与 F13–F20 也能录', () => {
  const ev = (o: Partial<ModEv>): ModEv => ({ key: '', code: '', ctrl: false, meta: false, alt: false, shift: false, ...o });
  assert.equal(hotkeyFromEvent(ev({ key: '`', code: 'Backquote', meta: true }), 'macos'), 'CommandOrControl+`');
  assert.equal(hotkeyFromEvent(ev({ key: ' ', code: 'Space', meta: true, shift: true }), 'macos'), 'CommandOrControl+Shift+Space');
  assert.equal(hotkeyFromEvent(ev({ key: '\\', code: 'Backslash', alt: true }), 'windows'), 'Alt+\\');
  assert.equal(hotkeyFromEvent(ev({ key: 'ArrowUp', code: 'ArrowUp', meta: true, alt: true }), 'macos'), 'CommandOrControl+Alt+Up');
  assert.equal(hotkeyFromEvent(ev({ key: 'F20', code: 'F20', meta: true }), 'macos'), 'CommandOrControl+F20');
  assert.equal(hotkeyLabel('CommandOrControl+Shift+Space', 'macos'), '⌘ + Shift + Space');
  assert.equal(hotkeyLabel('CommandOrControl+Alt+Up', 'windows'), 'Ctrl + Alt + ↑');
  assert.equal(hotkeyLabel('CommandOrControl+`', 'macos'), '⌘ + `');
});
test('录不进时的提示：缺修饰键与主键不能用分开说', () => {
  const ev = (o: Partial<ModEv>): ModEv => ({ key: '', code: '', ctrl: false, meta: false, alt: false, shift: false, ...o });
  assert.equal(hotkeyHint(ev({ code: 'KeyC', shift: true }), 'macos'), '至少需要包含 ⌘、⌃ 或 ⌥');
  assert.equal(hotkeyHint(ev({ code: 'KeyC', meta: true }), 'windows'), '至少需要包含 Ctrl 或 Alt');
  assert.match(hotkeyHint(ev({ code: 'Enter', meta: true }), 'macos'), /不能用作快捷键/);
});

// 片段快捷键可以是连按两下修饰键（M25 规则 13）
test('连按两下修饰键的标签', () => {
  assert.equal(hotkeyLabel('Double+Alt', 'macos'), '⌥ ⌥');
  assert.equal(hotkeyLabel('Double+Alt', 'windows'), 'Alt Alt');
  assert.equal(hotkeyLabel('Double+Command', 'macos'), '⌘ ⌘');
  assert.equal(hotkeyLabel('Double+Control', 'macos'), '⌃ ⌃');
  assert.equal(hotkeyLabel('Double+Control', 'windows'), 'Ctrl Ctrl');
  assert.equal(hotkeyLabel('Double+Shift', 'macos'), '⇧ ⇧');
  assert.equal(hotkeyLabel('Double+Shift', 'windows'), 'Shift Shift');
  assert.ok(isDoubleTap('Double+Alt') && !isDoubleTap('Alt+Shift+S') && !isDoubleTap(''));
});
test('录制框里连按两下修饰键', () => {
  const ev = (down: boolean, key: string, o: Partial<TapEv> = {}): TapEv => ({
    down, key, ctrl: key === 'Control', meta: key === 'Meta', alt: down && key === 'Alt', shift: key === 'Shift' && down, repeat: false, ...o,
  });
  // 按下再松开 ⌥、350 ms 内又按下 ⌥ → Double+Alt；单按一下什么都不记
  const run = (steps: [TapEv, number][], os: 'macos' | 'windows' = 'macos') => {
    let st: Tap = null, got: string | null = null;
    for (const [e, t] of steps) {
      let h: string | null;
      [st, h] = tapStep(st, e, t, os);
      got = h ?? got;
    }
    return got;
  };
  const up = (key: string) => ev(false, key, { ctrl: false, meta: false });
  assert.equal(run([[ev(true, 'Alt'), 0], [up('Alt'), 80], [ev(true, 'Alt'), 200]]), 'Double+Alt');
  assert.equal(run([[ev(true, 'Alt'), 0], [up('Alt'), 80]]), null);
  assert.equal(run([[ev(true, 'Meta'), 0], [up('Meta'), 80], [ev(true, 'Meta'), 200]]), 'Double+Command');
  assert.equal(run([[ev(true, 'Shift'), 0], [up('Shift'), 80], [ev(true, 'Shift'), 200]], 'windows'), 'Double+Shift');
  assert.equal(run([[ev(true, 'Control'), 0], [up('Control'), 80], [ev(true, 'Control'), 200]], 'windows'), 'Double+Control');
  // Windows 不支持 Win 键
  assert.equal(run([[ev(true, 'Meta'), 0], [up('Meta'), 80], [ev(true, 'Meta'), 200]], 'windows'), null);
  // 间隔太长、按得太久、中间按了别的键或别的修饰键：不记
  assert.equal(run([[ev(true, 'Alt'), 0], [up('Alt'), 80], [ev(true, 'Alt'), 500]]), null);
  assert.equal(run([[ev(true, 'Alt'), 0], [up('Alt'), 400], [ev(true, 'Alt'), 450]]), null);
  assert.equal(run([[ev(true, 'Alt'), 0], [ev(true, 'a', { alt: true }), 40], [up('Alt'), 80], [ev(true, 'Alt'), 200]]), null);
  assert.equal(run([[ev(true, 'Alt'), 0], [up('Alt'), 80], [ev(true, 'Meta'), 150]]), null);
  assert.equal(run([[ev(true, 'Alt'), 0], [up('Alt'), 80], [ev(true, 'Meta'), 150], [up('Meta'), 180], [ev(true, 'Alt'), 220]]), null);
  // 按着 ⌘ 再按 ⌥ 不算
  assert.equal(run([[ev(true, 'Alt', { meta: true }), 0], [up('Alt'), 80], [ev(true, 'Alt', { meta: true }), 200]]), null);
  // 按住时的重复按下不改状态
  assert.equal(run([[ev(true, 'Alt'), 0], [ev(true, 'Alt', { repeat: true }), 30], [up('Alt'), 80], [ev(true, 'Alt'), 200]]), 'Double+Alt');
});

test('布局只改变 macOS 键帽，Option 字符和死键仍按物理键注册', () => {
  for (const [code, key, cap, protocol] of [
    ['KeyY', 'y', 'Y', 'Y'], ['KeyY', 'z', 'Z', 'Y'], ['KeyQ', 'a', 'A', 'Q'],
    ['KeyE', 'Dead', 'E', 'E'], ['KeyC', 'ç', 'C', 'C'], ['Quote', 'ä', 'Ä', "'"],
    ['Digit2', 'é', 'É', '2'], ['Backslash', ']', ']', '\\'],
  ]) {
    const ev = { code, key, meta: false, alt: true, shift: false, ctrl: false };
    assert.equal(hotkeyFromEvent(ev, 'macos'), 'Alt+' + protocol);
    assert.equal(hotkeyLabel('Alt+' + protocol, 'macos', { [protocol]: cap }), '⌥ + ' + cap);
  }
});

test('Windows 按注册使用的 VK 保存，AltGr 输入不抢占快捷键', () => {
  const ev = { key: 'z', code: 'KeyY', ctrl: true, alt: false, shift: false, meta: false, keyCode: 90 };
  assert.equal(hotkeyFromEvent(ev, 'windows'), 'CommandOrControl+Z');
  assert.equal(hotkeyFromEvent({ ...ev, key: 'm', code: 'Semicolon', keyCode: 77 }, 'windows'), 'CommandOrControl+M');
  assert.equal(hotkeyFromEvent({ ...ev, alt: true, altGraph: true }, 'windows'), null);
});

test('组字和长按重复都不录制', () => {
  const ev = { key: 'e', code: 'KeyE', ctrl: false, alt: true, shift: false, meta: false };
  for (const extra of [{ isComposing: true }, { repeat: true }, { keyCode: 229 }, { key: 'Process' }]) {
    assert.equal(hotkeyFromEvent({ ...ev, ...extra }, 'macos'), null);
  }
});
