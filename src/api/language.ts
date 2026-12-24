import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { Language } from '../locale';

export const setUiLanguage = (language: Language) => invoke<void>('set_ui_language', { language });
export const onUiLanguage = (apply: (language: string) => void) =>
  listen<string>('ui-language-changed', e => apply(e.payload));
export const systemLocale = () => invoke<import('../locale').SystemLocale>('system_locale');
