// 更新窗口（update.html，M28 规则 8）的纯函数，便于单测。

/** 下载进度的文字：知道总量给整数百分比，不知道（null 或 0）给已下载多少 MB */
export function progressText(done: number, total: number | null): string {
  return total ? `正在下载 ${Math.floor((done / total) * 100)}%` : `正在下载 ${(done / 1048576).toFixed(1)} MB`;
}
