// 更新窗口（update.html，M28 规则 8、9），只在官方构建里打开：打开即检查；有新版本时显示版本号、更新说明（纯文本）、
// 跨大版本提示与三个按钮；点“更新”后下载（显示进度）、验签、安装，装好由后端重启。
import './update.css';
import { onUpdateProgress, updateCheck, updateDismiss, updateInstall } from '../api/update';
import { error as logError } from '../api/log';
import type { AppError } from '../api/types';
import { progressText } from './view';

addEventListener('error', (e) => void logError(`更新窗口错误：${e.message}`));
addEventListener('unhandledrejection', (e) => void logError(`更新窗口未处理的拒绝：${String(e.reason)}`));

const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const title = $('title'), cur = $('cur'), warn = $('warn'), notes = $('notes'), status = $('status');
const bar = $<HTMLProgressElement>('bar');
const go = $<HTMLButtonElement>('go'), later = $<HTMLButtonElement>('later'), ignore = $<HTMLButtonElement>('ignore'), close = $<HTMLButtonElement>('close');

/** 点了“更新”、还没出结果：按钮都禁用，Esc 不理 */
let installing = false;

const message = (e: unknown) => (e as AppError)?.message ?? String(e);

/** 只留“关闭”，状态行显示 `text`（出错时用警示色） */
function onlyClose(text: string, err: boolean) {
  status.textContent = text;
  status.classList.toggle('err', err);
  bar.hidden = true;
  go.hidden = later.hidden = ignore.hidden = true;
  close.hidden = false;
  close.disabled = false;
  close.focus();
}

const dismiss = (ignoreIt: boolean) => void updateDismiss(ignoreIt).catch((e) => void logError(`关闭更新窗口失败：${message(e)}`));

go.addEventListener('click', async () => {
  installing = true;
  for (const b of [go, later, ignore, close]) b.disabled = true;
  status.classList.remove('err');
  status.textContent = progressText(0, null);
  bar.hidden = false;
  bar.removeAttribute('value');
  try {
    await updateInstall();
  } catch (e) {
    installing = false;
    onlyClose(message(e), true);
  }
});
later.addEventListener('click', () => dismiss(false));
close.addEventListener('click', () => dismiss(false));
ignore.addEventListener('click', () => dismiss(true));
addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && !installing) {
    e.preventDefault();
    dismiss(false);
  }
});

await onUpdateProgress(({ done, total }) => {
  if (!installing) return;
  // 下载完就是在验签、安装；不知道总量时后端不告诉下载完，一直显示已下载多少
  if (total && done >= total) {
    status.textContent = '正在安装，完成后自动重启…';
    bar.removeAttribute('value');
    return;
  }
  status.textContent = progressText(done, total);
  if (total) bar.value = Math.floor((done / total) * 100);
});

try {
  const u = await updateCheck();
  if (!u) {
    title.textContent = '已是最新版本';
    onlyClose('', false);
  } else {
    title.textContent = `新版本 ${u.version}`;
    cur.textContent = `当前 ${u.current}`;
    // 只用 textContent：更新说明来自服务端，当纯文本显示
    notes.textContent = u.notes;
    notes.hidden = false;
    warn.textContent = u.warning ?? '';
    warn.hidden = !u.warning;
    status.textContent = '';
    go.hidden = later.hidden = ignore.hidden = false;
    close.hidden = true;
    go.focus();
  }
} catch (e) {
  title.textContent = '检查更新失败';
  onlyClose(message(e), true);
}
