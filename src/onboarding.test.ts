import { test } from 'node:test';
import assert from 'node:assert/strict';
import { languageHint, nextStep, onboardSteps } from './onboarding.ts';

test('onboardSteps：macOS 三步，Windows 没有辅助功能', () => {
  assert.deepEqual(onboardSteps('macos'), ['hotkey', 'accessibility', 'autostart']);
  assert.deepEqual(onboardSteps('windows'), ['hotkey', 'autostart']);
});

test('nextStep 按顺序推进，最后一步之后为 null', () => {
  const mac = onboardSteps('macos'), win = onboardSteps('windows');
  assert.equal(nextStep(mac, 'hotkey'), 'accessibility');
  assert.equal(nextStep(mac, 'accessibility'), 'autostart');
  assert.equal(nextStep(win, 'hotkey'), 'autostart');
  assert.equal(nextStep(mac, 'autostart'), null);
  assert.equal(nextStep(win, 'autostart'), null);
});

test('商店版在辅助功能后完成引导，不显示开机启动', () => {
  const steps = onboardSteps('macos', true);
  assert.deepEqual(steps, ['privacy', 'hotkey', 'accessibility']);
  assert.equal(nextStep(steps, 'privacy'), 'hotkey');
  assert.equal(nextStep(steps, 'accessibility'), null);
});

test('商店引导说明语言和翻译偏好，官网引导不引用商店设置', () => {
  assert.equal(languageHint(false), '');
  assert.match(languageHint(true), /通用.*界面语言.*翻译/);
});
