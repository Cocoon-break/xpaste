import { test } from 'node:test';
import assert from 'node:assert/strict';
import { keyAction, type KeyCtx, type KeyEv } from './keymap.ts';

const ctx = (o: Partial<KeyCtx> = {}): KeyCtx => ({
  inSearch: true, onControl: false, searchHasText: false, menuOpen: false, hasSel: true, canUndo: false, dialogOpen: false, selIsSnip: false, inSnip: false, multi: 0, selTranslatable: false, selPlain: false, app: false, sug: false, compact: false, peek: false, filtered: false, meme: false, inMeme: false, selIsMeme: false, edit: false, selEditable: false, ...o,
});
const ev = (o: Partial<KeyEv>): KeyEv => ({ key: '', code: '', mod: false, alt: false, shift: false, repeat: false, ...o });

test('↓ 按住时 instant', () =>
  assert.deepEqual(keyAction(ev({ key: 'ArrowDown', repeat: true }), ctx()), { t: 'move', d: 1, instant: true }));

test('Mod+3 复制第 3 条', () =>
  assert.deepEqual(keyAction(ev({ code: 'Digit3', mod: true }), ctx()), { t: 'copyIndex', i: 2 }));

test('Backspace 搜索框有字时不删记录', () =>
  assert.equal(keyAction(ev({ key: 'Backspace' }), ctx({ searchHasText: true })), null));

test('单独 Backspace 搜索框为空时也不删记录', () =>
  assert.equal(keyAction(ev({ key: 'Backspace' }), ctx()), null));

test('Mod+Backspace 搜索框为空时删除', () =>
  assert.deepEqual(keyAction(ev({ key: 'Backspace', mod: true }), ctx()), { t: 'delete' }));

test('Mod+Backspace 搜索框有字时不删记录', () =>
  assert.equal(keyAction(ev({ key: 'Backspace', mod: true }), ctx({ searchHasText: true })), null));

test('Delete 搜索框为空时删除', () =>
  assert.deepEqual(keyAction(ev({ key: 'Delete' }), ctx()), { t: 'delete' }));

test('Mod+Shift+P 钉在屏幕上，Mod+P 切换常用', () => {
  assert.deepEqual(keyAction(ev({ key: 'P', mod: true, shift: true }), ctx()), { t: 'pinScreen' });
  assert.equal(keyAction(ev({ key: 'P', mod: true, shift: true, repeat: true }), ctx()), null);
  assert.deepEqual(keyAction(ev({ key: 'p', mod: true }), ctx()), { t: 'favorite' });
  for (const state of [{ hasSel: false }, { selIsSnip: true }, { selIsMeme: true }, { multi: 2 }]) {
    assert.equal(keyAction(ev({ key: 'p', mod: true }), ctx(state)), null);
  }
});

test('Esc 先清搜索再隐藏', () => {
  assert.deepEqual(keyAction(ev({ key: 'Escape' }), ctx({ searchHasText: true })), { t: 'clearSearch' });
  assert.deepEqual(keyAction(ev({ key: 'Escape' }), ctx()), { t: 'hide' });
});

test('Mod+Z 搜索框有字时交给输入框', () => {
  assert.equal(keyAction(ev({ key: 'z', mod: true }), ctx({ canUndo: true, searchHasText: true })), null);
  assert.deepEqual(keyAction(ev({ key: 'z', mod: true }), ctx({ canUndo: true })), { t: 'undo' });
});

test('Mod+Shift+Z 不触发撤销', () =>
  assert.equal(keyAction(ev({ key: 'Z', mod: true, shift: true }), ctx({ canUndo: true })), null));

test('菜单打开时只有 Esc 和 ↑↓', () => {
  assert.deepEqual(keyAction(ev({ key: 'Escape' }), ctx({ menuOpen: true })), { t: 'menuClose' });
  assert.deepEqual(keyAction(ev({ key: 'ArrowUp' }), ctx({ menuOpen: true })), { t: 'menuMove', d: -1 });
  assert.equal(keyAction(ev({ key: 'Enter' }), ctx({ menuOpen: true })), null);
});

test('Shift+F10 打开菜单；焦点在按钮上时字符不转搜索', () => {
  assert.deepEqual(keyAction(ev({ key: 'F10', shift: true }), ctx({ inSearch: false })), { t: 'menu' });
  assert.deepEqual(keyAction(ev({ key: 'a' }), ctx({ inSearch: false })), { t: 'focusSearch' });
  assert.equal(keyAction(ev({ key: 'a' }), ctx({ inSearch: false, onControl: true })), null);
});

test('Mod+→ 切换分类', () =>
  assert.deepEqual(keyAction(ev({ key: 'ArrowRight', mod: true }), ctx()), { t: 'filter', d: 1 }));

test('按住不重复触发删除、复制、切换常用', () => {
  assert.equal(keyAction(ev({ key: 'Backspace', mod: true, repeat: true }), ctx()), null);
  assert.equal(keyAction(ev({ key: 'Delete', repeat: true }), ctx()), null);
  assert.equal(keyAction(ev({ key: 'Enter', repeat: true }), ctx()), null);
  assert.equal(keyAction(ev({ key: 'p', mod: true, repeat: true }), ctx()), null);
});

test('菜单打开时 Tab 关闭菜单', () =>
  assert.deepEqual(keyAction(ev({ key: 'Tab' }), ctx({ menuOpen: true })), { t: 'menuClose' }));

test('按住 Mod+数字不连续复制', () =>
  assert.equal(keyAction(ev({ code: 'Digit3', mod: true, repeat: true }), ctx()), null));

test('dialog_open_blocks_panel_actions', () => {
  const c = ctx({ dialogOpen: true, hasSel: true });
  for (const k of ['Escape', 'Delete', 'Enter']) assert.equal(keyAction(ev({ key: k }), c), null);
  assert.equal(keyAction(ev({ key: '1', code: 'Digit1', mod: true }), c), null);
});

test('Mod+, 打开设置', () => assert.deepEqual(keyAction(ev({ key: ',', mod: true }), ctx()), { t: 'settings' }));

test('⌃ + 字母不进搜索框，⌃ + Enter 不复制（macOS 上 ⌃ 不是 Mod）', () => {
  const base = { key: '', code: '', mod: false, alt: false, shift: false, repeat: false };
  const ctx = { inSearch: false, onControl: false, searchHasText: false, menuOpen: false, hasSel: true, canUndo: false, dialogOpen: false, selIsSnip: false, inSnip: false, multi: 0, selTranslatable: false, selPlain: false, app: false, sug: false, compact: false, peek: false, filtered: false, meme: false, inMeme: false, selIsMeme: false, edit: false, selEditable: false };
  assert.equal(keyAction({ ...base, key: 'a', code: 'KeyA', ctrl: true }, ctx), null);
  assert.deepEqual(keyAction({ ...base, key: 'a', code: 'KeyA' }, ctx), { t: 'focusSearch' });
  assert.equal(keyAction({ ...base, key: 'Enter', code: 'Enter', ctrl: true }, ctx), null);
  assert.deepEqual(keyAction({ ...base, key: 'Enter', code: 'Enter' }, ctx), { t: 'copy' });
});

test('片段键位', () => {
  const k = (o: Partial<KeyEv>, c: Partial<KeyCtx> = {}) => keyAction(ev(o), ctx(c));
  assert.deepEqual(k({ key: 's', mod: true }), { t: 'saveSnippet' });
  assert.equal(k({ key: 's', mod: true }, { selIsSnip: true }), null);
  assert.deepEqual(k({ key: 'e', mod: true }, { selIsSnip: true }), { t: 'editSnippet' });
  assert.equal(k({ key: 'e', mod: true }, { selIsSnip: true, multi: 2 }), null);
  assert.deepEqual(k({ key: 'n', mod: true }), { t: 'newSnippet' });
  assert.deepEqual(k({ key: 'a', mod: true }, { inSnip: true }), { t: 'selectAll' });
  assert.equal(k({ key: 'a', mod: true }, { inSnip: true, searchHasText: true }), null);
  assert.deepEqual(k({ key: 'ArrowDown', shift: true }, { inSnip: true }), { t: 'extend', d: 1 });
  assert.deepEqual(k({ key: 'Escape' }, { multi: 2, searchHasText: true }), { t: 'clearMulti' });
  for (const o of [{ key: 's', mod: true }, { key: 'n', mod: true }, { key: 'Escape' }])
    assert.equal(k(o, { dialogOpen: true, multi: 2 }), null);
});

test('Mod+T 翻译', () => {
  const t = ev({ key: 't', code: 'KeyT', mod: true });
  assert.deepEqual(keyAction(t, ctx({ hasSel: true, selTranslatable: true })), { t: 'translate' });
  assert.equal(keyAction({ ...t, repeat: true }, ctx({ hasSel: true, selTranslatable: true })), null);
  assert.equal(keyAction(t, ctx({ hasSel: true, selTranslatable: false })), null);
  assert.equal(keyAction(t, ctx({ hasSel: true, selTranslatable: true, multi: 2 })), null);
  assert.equal(keyAction(t, ctx({ hasSel: true, selTranslatable: true, dialogOpen: true })), null);
});

// 精简模式（M27 规则 7–9）
const cx = (o: Partial<KeyCtx> = {}) => ctx({ compact: true, ...o });

test('精简：搜索框为空按空格开关预览；有字时空格照常输入', () => {
  assert.deepEqual(keyAction(ev({ key: ' ' }), cx()), { t: 'peek' });
  assert.equal(keyAction(ev({ key: ' ' }), cx({ searchHasText: true })), null);
  assert.deepEqual(keyAction(ev({ key: ' ' }), cx({ peek: true })), { t: 'peek' });
  // 预览开着、搜索框有字时空格也照常输入（M27 规则 8），不关预览
  assert.equal(keyAction(ev({ key: ' ' }), cx({ peek: true, searchHasText: true })), null);
  assert.equal(keyAction(ev({ key: ' ' }), cx({ inSearch: false, onControl: true })), null);
});

test('精简：Mod+Y 有字没字都开关预览', () => {
  assert.deepEqual(keyAction(ev({ key: 'y', mod: true }), cx()), { t: 'peek' });
  assert.deepEqual(keyAction(ev({ key: 'y', mod: true }), cx({ searchHasText: true })), { t: 'peek' });
});

test('精简：Esc 先关预览，再清搜索，再回到全部，最后隐藏', () => {
  assert.deepEqual(keyAction(ev({ key: 'Escape' }), cx({ peek: true, searchHasText: true, multi: 2 })), { t: 'peekClose' });
  assert.deepEqual(keyAction(ev({ key: 'Escape' }), cx({ searchHasText: true, filtered: true })), { t: 'clearSearch' });
  assert.deepEqual(keyAction(ev({ key: 'Escape' }), cx({ filtered: true })), { t: 'clearFilter' });
  assert.deepEqual(keyAction(ev({ key: 'Escape' }), cx()), { t: 'hide' });
  assert.deepEqual(keyAction(ev({ key: 'Escape' }), cx({ peek: true, menuOpen: true })), { t: 'menuClose' });
});

test('精简：搜索框为空按 ⌫ 去掉分类标签', () => {
  assert.deepEqual(keyAction(ev({ key: 'Backspace' }), cx({ filtered: true })), { t: 'clearFilter' });
  assert.equal(keyAction(ev({ key: 'Backspace' }), cx({ filtered: true, searchHasText: true })), null);
  assert.equal(keyAction(ev({ key: 'Backspace' }), cx()), null);
  assert.deepEqual(keyAction(ev({ key: 'Backspace', mod: true }), cx({ filtered: true })), { t: 'delete' });
});

test('精简：Mod+T 打开预览并翻译', () =>
  assert.deepEqual(keyAction(ev({ key: 't', mod: true }), cx({ selTranslatable: true })), { t: 'peekTranslate' }));

test('完整面板不受精简规则影响', () => {
  assert.deepEqual(keyAction(ev({ key: ' ' }), ctx({ inSearch: false })), { t: 'focusSearch' });
  assert.equal(keyAction(ev({ key: ' ' }), ctx()), null);
  assert.equal(keyAction(ev({ key: 'y', mod: true }), ctx()), null);
  assert.deepEqual(keyAction(ev({ key: 'Escape' }), ctx({ filtered: true })), { t: 'hide' });
  assert.equal(keyAction(ev({ key: 'Backspace' }), ctx({ filtered: true })), null);
  assert.deepEqual(keyAction(ev({ key: 't', mod: true }), ctx({ selTranslatable: true })), { t: 'translate' });
});

test('Shift+Enter：有文字的记录粘贴为纯文本，其余照常粘贴（M09 规则 7）', () => {
  const k = (o: Partial<KeyEv>, c: Partial<KeyCtx> = {}) => keyAction(ev(o), ctx(c));
  assert.deepEqual(k({ key: 'Enter', shift: true }, { selPlain: true }), { t: 'copyPlain' });
  assert.deepEqual(k({ key: 'Enter', shift: true }), { t: 'copy' });
  assert.deepEqual(k({ key: 'Enter' }, { selPlain: true }), { t: 'copy' });
  assert.equal(k({ key: 'Enter', shift: true, repeat: true }, { selPlain: true }), null);
  // 多选时退回 copy，由 copyRecord 忽略（M25 规则 6）
  assert.deepEqual(k({ key: 'Enter', shift: true }, { selPlain: true, multi: 2 }), { t: 'copy' });
});

test('来源筛选：Tab 接受建议，⌫ / Esc 去掉胶囊（M29 规则 2、5）', () => {
  const k = (o: Partial<KeyEv>, c: Partial<KeyCtx> = {}) => keyAction(ev(o), ctx(c));
  assert.deepEqual(k({ key: 'Tab' }, { sug: true }), { t: 'acceptSug' });
  // 没有建议、按着 Shift、焦点不在搜索框：交还浏览器默认的移焦点
  assert.equal(k({ key: 'Tab' }), null);
  assert.equal(k({ key: 'Tab', shift: true }, { sug: true }), null);
  assert.equal(k({ key: 'Tab' }, { sug: true, inSearch: false }), null);
  assert.deepEqual(k({ key: 'Backspace' }, { app: true }), { t: 'clearApp' });
  assert.equal(k({ key: 'Backspace' }, { app: true, searchHasText: true }), null);
  // Esc：先清空搜索词，再去掉胶囊，最后隐藏
  assert.deepEqual(k({ key: 'Escape' }, { app: true, searchHasText: true }), { t: 'clearSearch' });
  assert.deepEqual(k({ key: 'Escape' }, { app: true }), { t: 'clearApp' });
  assert.deepEqual(k({ key: 'Escape' }), { t: 'hide' });
  // 精简模式：胶囊先于分类标签去掉
  assert.deepEqual(k({ key: 'Backspace' }, { app: true, compact: true, filtered: true }), { t: 'clearApp' });
  assert.deepEqual(k({ key: 'Escape' }, { app: true, compact: true, filtered: true }), { t: 'clearApp' });
  assert.deepEqual(k({ key: 'Backspace' }, { compact: true, filtered: true }), { t: 'clearFilter' });
  // 多选时 Esc 先取消选择
  assert.deepEqual(k({ key: 'Escape' }, { app: true, multi: 2 }), { t: 'clearMulti' });
});

test('按住 ⌫ 删搜索词：删空之后的连发不去掉来源胶囊和分类标签', () => {
  const k = (o: Partial<KeyEv>, c: Partial<KeyCtx> = {}) => keyAction(ev(o), ctx(c));
  assert.equal(k({ key: 'Backspace', repeat: true }, { app: true }), null);
  assert.equal(k({ key: 'Backspace', repeat: true }, { compact: true, filtered: true }), null);
  assert.deepEqual(k({ key: 'Backspace' }, { compact: true, filtered: true }), { t: 'clearFilter' });
});

test('多选不再只限“片段”分类：Shift + ↑↓ 在任何分类里都连选（M09 规则 8）', () => {
  const k = (o: Partial<KeyEv>, c: Partial<KeyCtx> = {}) => keyAction(ev(o), ctx(c));
  assert.deepEqual(k({ key: 'ArrowDown', shift: true }), { t: 'extend', d: 1 });
  assert.deepEqual(k({ key: 'ArrowUp', shift: true }, { inSnip: false }), { t: 'extend', d: -1 });
  // Mod + A 全选仍只在“片段”分类
  assert.equal(k({ key: 'a', mod: true }), null);
});

test('Mod+E: snippet edits, history record makes meme', () => {
  const k = (c: Partial<KeyCtx>) => keyAction(ev({ key: 'e', mod: true }), ctx(c));
  assert.deepEqual(k({ selIsSnip: true, meme: true }), { t: 'editSnippet' });
  assert.deepEqual(k({ meme: true }), { t: 'makeMeme' });
  // 多选时按选中的先后一起带过去
  assert.deepEqual(k({ meme: true, multi: 3 }), { t: 'makeMeme' });
  // 表情包制作关着、没有选中：不做事
  assert.equal(k({}), null);
  assert.equal(k({ meme: true, hasSel: false }), null);
});

test('“表情包”分类的键位', () => {
  const k = (o: Partial<KeyEv>, c: Partial<KeyCtx> = {}) => keyAction(ev(o), ctx({ meme: true, inMeme: true, selIsMeme: true, ...c }));
  // Mod+E 是接着改，不是“做表情包”（不会提示“这几条做不了表情包”）
  assert.deepEqual(k({ key: 'e', mod: true }), { t: 'editMeme' });
  assert.equal(k({ key: 'e', mod: true }, { hasSel: false, selIsMeme: false }), null);
  // ←/→ 搜索框为空时按格移动，有字时留给输入光标
  assert.deepEqual(k({ key: 'ArrowRight' }), { t: 'cell', d: 1 });
  assert.deepEqual(k({ key: 'ArrowLeft' }), { t: 'cell', d: -1 });
  assert.equal(k({ key: 'ArrowLeft' }, { searchHasText: true }), null);
  // Mod+←/→ 照常切换分类；↑/↓ 照常移动（由面板按行换算）；Shift+↑/↓ 不连选
  assert.deepEqual(k({ key: 'ArrowRight', mod: true }), { t: 'filter', d: 1 });
  assert.deepEqual(k({ key: 'ArrowDown', shift: true }), { t: 'move', d: 1, instant: false });
  // 切换常用、存为片段不适用；删除、直接贴照常
  assert.equal(k({ key: 'p', mod: true }), null);
  assert.equal(k({ key: 's', mod: true }), null);
  assert.deepEqual(k({ key: 'Delete' }), { t: 'delete' });
  assert.deepEqual(k({ key: 'Backspace', mod: true }), { t: 'delete' });
  assert.deepEqual(k({ code: 'Digit2', mod: true }), { t: 'copyIndex', i: 1 });
});

test('“全部”搜索结果里选中表情包：Mod+E 也是接着改，不能切换常用', () => {
  const k = (o: Partial<KeyEv>) => keyAction(ev(o), ctx({ meme: true, selIsMeme: true }));
  assert.deepEqual(k({ key: 'e', mod: true }), { t: 'editMeme' });
  assert.equal(k({ key: 'p', mod: true }), null);
  assert.equal(k({ key: 'ArrowLeft' }), null);
  // 多选里当前选中的是表情包：接着改它，不去“做表情包”（不会提示做不了）
  assert.deepEqual(keyAction(ev({ key: 'e', mod: true }), ctx({ meme: true, selIsMeme: true, multi: 3 })), { t: 'editMeme' });
});

test('Mod+G 只对单条图片改字，其余提示', () => {
  const g = ev({ key: 'g', code: 'KeyG', mod: true });
  assert.deepEqual(keyAction(g, ctx({ edit: true, selEditable: true })), { t: 'editText' });
  // 文本、片段、表情包，多选：提示“这条改不了字”
  assert.deepEqual(keyAction(g, ctx({ edit: true })), { t: 'editNone' });
  assert.deepEqual(keyAction(g, ctx({ edit: true, selIsSnip: true })), { t: 'editNone' });
  assert.deepEqual(keyAction(g, ctx({ edit: true, selIsMeme: true, inMeme: true })), { t: 'editNone' });
  assert.deepEqual(keyAction(g, ctx({ edit: true, selEditable: true, multi: 2 })), { t: 'editNone' });
  // 没开、没有选中、连发、带别的修饰键、不带 Mod：不管
  assert.equal(keyAction(g, ctx({ selEditable: true })), null);
  assert.equal(keyAction(g, ctx({ edit: true, hasSel: false })), null);
  assert.equal(keyAction({ ...g, repeat: true }, ctx({ edit: true, selEditable: true })), null);
  assert.equal(keyAction({ ...g, shift: true }, ctx({ edit: true, selEditable: true })), null);
  assert.equal(keyAction({ ...g, mod: false }, ctx({ edit: true, selEditable: true })), null);
  assert.equal(keyAction(g, ctx({ edit: true, selEditable: true, dialogOpen: true })), null);
});
