import type { LineStyle } from './api/types';

// 晾衣绳样式选择器只在带 pro/ 的构建里有；没有时 glob 为空，这一项一直隐藏。
// 类型在这里写一份，不引用 pro/ 里的文件：公开源码里没有它，tsc 也得过
export type StylePicker = { set(value: LineStyle, locked: boolean): void };
export const stylePickerMods = import.meta.glob<{
  mountStylePicker(el: HTMLElement, value: LineStyle, locked: boolean, onChange: (v: LineStyle) => void): StylePicker;
}>('../pro/web/style/picker.ts');
