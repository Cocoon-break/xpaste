// 更新窗口（update.html）与 Rust 侧 src-tauri/src/commands/update.rs 的对接（M28 规则 8），只在官方构建里用。
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';

import type { UpdateView } from './types';

export type { UpdateView };

/** 检查更新并记下要装的版本；null 为已是最新。手动检查，忽略过的版本也照样返回。 */
export const updateCheck = () => invoke<UpdateView | null>('update_check');
/** 下载、验签、安装，装好后重启；已在安装时报“正在更新，请稍候”。 */
export const updateInstall = () => invoke<void>('update_install');
/** 关掉更新窗口；`ignore` 为 true 时记下“忽略这个版本”。 */
export const updateDismiss = (ignore: boolean) => invoke<void>('update_dismiss', { ignore });
/** 下载进度（字节数），`total` 不知道时为 null；只发给更新窗口。 */
export const onUpdateProgress = (cb: (p: { done: number; total: number | null }) => void): Promise<UnlistenFn> =>
  listen<{ done: number; total: number | null }>('update-progress', (e) => cb(e.payload), { target: getCurrentWindow().label });
