import type { Pro } from './api/line';

export interface StoreHost {
  api: typeof import('./api/store').storeApi;
  current(): Pro;
  update(pro: Pro): void;
  confirm(opts: { title: string; body: string; ok: string }): Promise<boolean>;
}
export interface StorePanel {
  refresh(): Promise<void>;
  paint(): void;
  focus(): void;
}
// 公开仓库也能独立做类型检查。非内购构建不会展开这个 glob。
export const storeMods = import.meta.glob<{
  mountStore(host: StoreHost): Promise<StorePanel>;
}>('../pro/web/store/panel.ts');
