// 首次启动引导（M18）的步骤顺序：辅助功能只在 macOS 需要
export type Step = 'privacy' | 'hotkey' | 'accessibility' | 'autostart';

export function onboardSteps(os: 'macos' | 'windows', mas = false): Step[] {
  const steps: Step[] = mas ? ['privacy', 'hotkey'] : ['hotkey'];
  if (os === 'macos') steps.push('accessibility');
  if (!mas) steps.push('autostart');
  return steps;
}

export const nextStep = (steps: Step[], cur: Step): Step | null => steps[steps.indexOf(cur) + 1] ?? null;

export const languageHint = (mas: boolean) => mas ? '在设置的“通用”里切换界面语言，在“翻译”里单独选择目标语言。' : '';
