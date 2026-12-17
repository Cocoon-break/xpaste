// 健康管家浮层（M35 规则 15），对接 src-tauri/src/commands/health.rs 与 src-tauri/src/health.rs、health_window.rs。
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type { HealthPayload } from './types';

export type HealthAction = 'restDone' | 'restSnooze' | 'drink' | 'waterSnooze';

/** 视图变了就发一次；`healthReady` 之后补发当前的。只收发给本窗口的 */
export const onHealthView = (cb: (p: HealthPayload) => void): Promise<UnlistenFn> =>
  listen<HealthPayload>('health-view', (e) => cb(e.payload), { target: getCurrentWindow().label });
/** 浮层上屏 / 藏起（前台全屏、截图、收起）；`healthReady` 之后补发当前的。只收发给本窗口的 */
export const onHealthShown = (cb: (shown: boolean) => void): Promise<UnlistenFn> =>
  listen<boolean>('health-shown', (e) => cb(e.payload), { target: getCurrentWindow().label });
/** 页面就绪，要一次当前载荷 */
export const healthReady = () => invoke<void>('health_ready');
/** 牌子按钮，点水珠、水洼、芽 = drink */
export const healthAction = (action: HealthAction) => invoke<void>('health_action', { action });
/** 能点的地方 `[x, y, w, h]`，窗口内逻辑像素；变了才报 */
export const healthHitRects = (rects: [number, number, number, number][]) => invoke<void>('health_hit_rects', { rects });
/** 拖完芽松手：位置存成可用区域宽度的比例 */
export const healthSproutX = (x: number) => invoke<void>('health_sprout_x', { x });

/* ---------- 样式预览（设计 4.7）：设置里点“预览”，浮层本地演一段，不改真实计时和杯数 ---------- */
export type HealthPreviewKind = 'rest' | 'water';
export type HealthPreview = { kind: HealthPreviewKind; style: string };
/** 设置（面板窗口）调：在设置所在的屏上演这个样式 */
export const healthPreview = (kind: HealthPreviewKind, style: string) => invoke<void>('health_preview', { kind, style });
/** 浮层收到预览；页面就绪时还在预览会补发一次。只收发给本窗口的 */
export const onHealthPreview = (cb: (p: HealthPreview) => void): Promise<UnlistenFn> =>
  listen<HealthPreview>('health-preview', (e) => cb(e.payload), { target: getCurrentWindow().label });
/** 浮层演完（点了牌子按钮或满 15 秒）：后端按真实视图显示或收起 */
export const healthPreviewEnd = () => invoke<void>('health_preview_end');
