import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { Pro } from './line';

export interface StoreStatus {
  pro: Pro;
  price: string | null;
  trialAvailable: boolean;
  outcome: 'ok' | 'pending' | 'cancelled' | 'unavailable' | 'failed';
}

export const storeApi = {
  status: (retry = false) => invoke<StoreStatus>('store_status', { retry }),
  buy: (trial: boolean) => invoke<StoreStatus>('store_buy', { trial }),
  restore: () => invoke<StoreStatus>('store_restore'),
  changed: (cb: () => void) => listen('store-changed', cb),
};
