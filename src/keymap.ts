// 键盘映射：按键 + 上下文 → 动作。规则顺序照原型的 keydown 处理器。纯函数。

export type KeyCtx = {
  inSearch: boolean;
  onControl: boolean;
  searchHasText: boolean;
  menuOpen: boolean;
  hasSel: boolean;
  canUndo: boolean;
  /** 任一 <dialog> 打开：面板按键全部交给对话框（Esc 由对话框的 cancel 处理） */
  dialogOpen: boolean;
  /** 选中的是片段 */
  selIsSnip: boolean;
  /** 当前在“片段”分类 */
  inSnip: boolean;
  /** 多选条数 */
  multi: number;
  /** 选中的记录可翻译（M26 规则 1） */
  selTranslatable: boolean;
  /** 选中项是文本、代码或链接：Shift+Enter 粘贴为纯文本（M09 规则 7） */
  selPlain: boolean;
  /** 搜索框里有来源胶囊（M29） */
  app: boolean;
  /** 搜索框右侧有“只看 xx”的建议 */
  sug: boolean;
  /** 精简模式（M27）、预览开着、分类不是“全部” */
  compact: boolean;
  peek: boolean;
  filtered: boolean;
  /** 表情包制作在这个构建里、且用户开着 */
  meme: boolean;
  /** 当前在“表情包”分类（网格）；选中的是表情包 */
  inMeme: boolean;
  selIsMeme: boolean;
  /** 改字在这个构建里、且用户开着；选中的是图片、文件记录 */
  edit: boolean;
  selEditable: boolean;
};

/** `mod` 是平台的 Mod 键：macOS 只认 ⌘（metaKey），Windows 只认 Ctrl；`ctrl` 是字面的 Control 键（macOS 的 ⌃），
 *  只用来排除——⌃ + 字母在 macOS 上是系统 / 文本编辑组合，不当作搜索输入或 Enter 复制 */
export type KeyEv = { key: string; code: string; mod: boolean; ctrl?: boolean; alt: boolean; shift: boolean; repeat: boolean };

export type Action =
  | { t: 'menuClose' }
  | { t: 'menuMove'; d: 1 | -1 }
  | { t: 'move'; d: 1 | -1; instant: boolean }
  | { t: 'copy' }
  | { t: 'copyPlain' }
  | { t: 'copyIndex'; i: number }
  | { t: 'favorite' }
  | { t: 'pinScreen' }
  | { t: 'filter'; d: 1 | -1 }
  | { t: 'undo' }
  | { t: 'delete' }
  | { t: 'clearSearch' }
  | { t: 'hide' }
  | { t: 'menu' }
  | { t: 'focusSearch' }
  | { t: 'settings' }
  | { t: 'saveSnippet' }
  | { t: 'editSnippet' }
  | { t: 'makeMeme' }
  | { t: 'editMeme' }
  | { t: 'editText' }
  | { t: 'editNone' }
  | { t: 'cell'; d: 1 | -1 }
  | { t: 'newSnippet' }
  | { t: 'selectAll' }
  | { t: 'extend'; d: 1 | -1 }
  | { t: 'clearMulti' }
  | { t: 'translate' }
  | { t: 'peek' }
  | { t: 'peekClose' }
  | { t: 'peekTranslate' }
  | { t: 'clearFilter' }
  | { t: 'acceptSug' }
  | { t: 'clearApp' }
  | null;

export const keyAction = (e: KeyEv, c: KeyCtx): Action => {
  const k = e.key, lk = k.toLowerCase();
  const vert = k === 'ArrowDown' ? 1 : k === 'ArrowUp' ? -1 : 0;
  if (c.dialogOpen) return null;
  if (c.menuOpen) {
    if (k === 'Escape' || k === 'Tab') return { t: 'menuClose' };
    return vert ? { t: 'menuMove', d: vert } : null;
  }
  if (e.mod && k === ',') return e.repeat ? null : { t: 'settings' };
  // 精简模式：空格（搜索框为空时）或 Mod+Y 开关预览；Esc 先关预览；搜索框为空时 Esc、⌫ 去掉分类标签（M27 规则 7–9）
  if (c.compact) {
    if (k === 'Escape' && c.peek) return { t: 'peekClose' };
    if (e.mod && lk === 'y' && !e.shift && !e.alt) return e.repeat ? null : { t: 'peek' };
    if (k === ' ' && !e.mod && !e.ctrl && !e.alt && !c.onControl && !c.searchHasText) return e.repeat ? null : { t: 'peek' };
  }
  // 来源筛选（M29 规则 2、5）：Tab 把建议变成胶囊；搜索框为空时 ⌫、Esc 去掉胶囊，先于精简模式的分类标签
  // ⌫ 不连发：按住删搜索词，删空之后的连发不该顺手把胶囊、分类标签也去掉
  const emptyBack = !c.searchHasText && !c.onControl && ((k === 'Escape' && c.multi < 2) || (k === 'Backspace' && !e.mod && !e.repeat));
  if (k === 'Tab' && c.sug && c.inSearch && !e.shift && !e.mod && !e.ctrl && !e.alt) return { t: 'acceptSug' };
  if (c.app && emptyBack) return { t: 'clearApp' };
  if (c.compact && c.filtered && emptyBack) return { t: 'clearFilter' };
  // 片段（M25 规则 5、6）；翻译（M26 规则 2，多选时不可翻译）；表情包制作
  if (e.mod && !e.shift && !e.alt && !e.repeat) {
    if (lk === 't' && c.selTranslatable && c.multi < 2) return { t: c.compact ? 'peekTranslate' : 'translate' };
    // 表情包上 Mod+E 是“接着改”（多选时看当前选中的那个）；表情包不能存为片段、不能加入常用
    if (lk === 'e' && c.selIsMeme) return { t: 'editMeme' };
    if ((lk === 's' || lk === 'p') && c.selIsMeme) return null;
    if (lk === 'e' && c.inMeme) return null;
    if (lk === 's' && c.hasSel && !c.selIsSnip) return { t: 'saveSnippet' };
    if (lk === 'e' && c.selIsSnip && c.multi < 2) return { t: 'editSnippet' };
    // 历史记录上 Mod+E 带着选中的（多选按先后）打开表情包制作；片段上仍是编辑片段
    if (lk === 'e' && c.meme && c.hasSel && !c.selIsSnip) return { t: 'makeMeme' };
    // 改字：只对单条图片，别的提示改不了
    if (lk === 'g' && c.edit && c.hasSel) return { t: c.selEditable && c.multi < 2 ? 'editText' : 'editNone' };
    if (lk === 'n') return { t: 'newSnippet' };
    if (lk === 'a' && c.inSnip && !c.searchHasText) return { t: 'selectAll' };
  }
  // “表情包”网格：← / → 在搜索框为空时按格移动，有字时留给输入光标
  if (c.inMeme && (k === 'ArrowLeft' || k === 'ArrowRight') && !e.mod && !e.ctrl && !e.alt && !e.shift && !c.searchHasText && !c.onControl) return { t: 'cell', d: k === 'ArrowRight' ? 1 : -1 };
  // Shift + ↑↓ 连选在所有分类里都有效（合并粘贴，M09 规则 8）；表情包网格里不连选
  if (vert && e.shift && !e.mod && !c.inMeme) return { t: 'extend', d: vert };
  if (vert) return { t: 'move', d: vert, instant: e.repeat };
  // 按住不连发：删除、复制（次数 +1）、切换常用都只认第一次按下
  if (k === 'Enter' && e.shift && c.selPlain && c.multi < 2 && !e.mod && !e.ctrl && !c.onControl && !e.repeat) return { t: 'copyPlain' };
  if (k === 'Enter' && !e.mod && !e.ctrl && !c.onControl && !e.repeat) return { t: 'copy' };
  const digit = /^Digit([1-9])$/.exec(e.code);
  if (digit && e.mod) return e.repeat ? null : { t: 'copyIndex', i: Number(digit[1]) - 1 };
  if (e.mod && e.shift && lk === 'p') return e.repeat ? null : { t: 'pinScreen' };
  if (e.mod && lk === 'p') return e.repeat || e.alt || !c.hasSel || c.selIsSnip || c.selIsMeme || c.multi >= 2 ? null : { t: 'favorite' };
  if (e.mod && (k === 'ArrowLeft' || k === 'ArrowRight')) return { t: 'filter', d: k === 'ArrowRight' ? 1 : -1 };
  if (e.mod && !e.shift && lk === 'z' && c.canUndo && !(c.inSearch && c.searchHasText)) return { t: 'undo' };
  // 单独 ⌫ 只作用于搜索框；删记录用 ⌦ 或 Mod+⌫
  if (((k === 'Delete' && !e.mod) || (k === 'Backspace' && e.mod)) && !c.searchHasText && c.hasSel && !c.onControl && !e.repeat) return { t: 'delete' };
  if (k === 'Escape' && c.multi >= 2) return { t: 'clearMulti' };
  if (k === 'Escape') return c.searchHasText ? { t: 'clearSearch' } : { t: 'hide' };
  if ((k === 'ContextMenu' || (e.shift && k === 'F10')) && c.hasSel) return { t: 'menu' };
  if (k.length === 1 && !c.inSearch && !c.onControl && !e.mod && !e.ctrl && !e.alt) return { t: 'focusSearch' };
  return null;
};
