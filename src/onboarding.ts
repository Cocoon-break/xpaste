// 首次启动引导（M18）的步骤顺序：辅助功能只在 macOS 需要
export type Step = 'privacy' | 'hotkey' | 'accessibility' | 'autostart';

export function onboardSteps(os: 'macos' | 'windows', mas = false): Step[] {
  const steps: Step[] = mas ? ['privacy', 'hotkey'] : ['hotkey'];
  if (os === 'macos') steps.push('accessibility');
  if (!mas) steps.push('autostart');
  return steps;
}

export const nextStep = (steps: Step[], cur: Step): Step | null => steps[steps.indexOf(cur) + 1] ?? null;
