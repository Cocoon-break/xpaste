import { formatCount } from './format.ts';
import { english } from './locale.ts';
// 随状态变化的界面文案（规格 M09、M19）
import type { Kind, PlatformInfo } from './api/types';

/** 能自动粘贴（macOS 已授权 / Windows）说“粘贴”，否则说“复制”。 */
export const copyVerb = (canPaste: boolean) => (canPaste ? '粘贴' : '复制');
/** 清空历史时保留的东西：开着表情包制作时把表情包也说上（库里的表情包不会被清空） */
export const keptNote = (memes: boolean) => (memes ? '手动添加到常用的记录、片段和表情包会保留' : '手动添加到常用的记录与片段会保留');
/** 设置“历史保留”“最多保存”下方的说明：这两项只管历史记录（M15 规则 3、4，M25 规则 1） */
export const keepHelp = (memes: boolean) => `只管历史记录：${memes ? '手动添加到常用的记录、片段和表情包' : '手动添加到常用的记录与片段'}不计入条数，也不会过期删除`;

/** 状态栏 Esc 提示：多选时 Esc 先取消选择（与 keymap 的 clearMulti 同序，M25 规则 6），其次搜索框有字时清空搜索。 */
export const escHint = (hasQuery: boolean, multi = false, app = false) => (multi ? '取消选择' : hasQuery ? '清空搜索' : app ? '去掉来源' : '隐藏');

/** 右键菜单按类型的打开动作（F07）；没有对应动作时为 null。图片只有来自文件时才能在文件管理器中显示。 */
export function openLabel(kind: Kind, hasFile: boolean, os: PlatformInfo['os']): string | null {
  if (kind === 'link') return '在浏览器中打开';
  if (kind === 'file' || kind === 'video' || (kind === 'image' && hasFile)) return os === 'macos' ? '在访达中显示' : '在资源管理器中显示';
  return null;
}

/** 设置“搜索文本文件内容”的说明：PDF 只有 macOS 读得出（系统的 PDFKit，M05 规则 2） */
export const fileTextHelp = (os: PlatformInfo['os']) =>
  `复制 txt、md、csv、json、代码${os === 'macos' ? '、PDF ' : ''}等文件时读入前 64 KB 供搜索，不显示；会让数据库变大`;

/** 设置“片段备份”一行的结果文字（M25 规则 11） */
export const exportNote = (r: { exported: number; skipped: number }, file: string) =>
  formatCount('exported', r.exported) + file + (r.skipped ? formatCount('skipped', r.skipped) : '');
type Report = { imported: number; skipped: number; invalid: number; cleared?: string[]; invalidKeywords?: number };
// 清空关键词的分两种说：重名的、不合规的（M25 规则 11、16）
const clearedNote = (r: Report) => {
  const bad = r.invalidKeywords ?? 0, dup = (r.cleared?.length ?? 0) - bad;
  const parts = [dup > 0 && formatCount('duplicateKeywords', dup), bad > 0 && formatCount('invalidKeywords', bad)].filter(Boolean);
  return parts.length ? `；${parts.join(english ? ', ' : '、')}，已清空关键词` : '';
};
// 跳过、不合规、清空关键词（M25 规则 12、16）的后半句
const rest = (r: Report) => (r.skipped ? formatCount('duplicates', r.skipped) : '') + (r.invalid ? formatCount('invalid', r.invalid) : '')
  + clearedNote(r);
export const importNote = (r: Report) => {
  if (!r.imported && !r.skipped && !r.invalid) return '文件里没有片段';
  if (!r.imported && r.skipped && !r.invalid) return formatCount('existing', r.skipped);
  return formatCount('imported', r.imported) + rest(r);
};
/** 从 Alfred 导入的结果（M25 规则 16）：`file` 是选的 .alfredsnippets 文件名，导入本机设置时不传。对话框里头半句加粗、后半句另起一行 */
export const alfredHead = (r: Report, file?: string) => english ? `${formatCount('imported', r.imported)} from ${file ?? 'Alfred'}` : `已从 ${file ?? 'Alfred'} 导入 ${r.imported} 个片段`;
export const alfredNote = (r: Report, file?: string) =>
  !r.imported && r.skipped && !r.invalid ? formatCount('existing', r.skipped) : alfredHead(r, file) + rest(r);
/** 导出文件的默认名：xPaste-片段-年-月-日.json（本地日期） */
export const snippetExportName = (d: Date) =>
  `xPaste-片段-${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}.json`;
