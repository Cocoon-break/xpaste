// 两个商店渠道都由 App Store 更新，只有 mas-store 接入私有功能与内购。
const channel = import.meta.env?.VITE_XPASTE_CHANNEL;
export const isStore = channel === 'mas-store';
export const isFreeMas = channel === 'mas';
export const isMas = isFreeMas || isStore;
