// 发版清单的测试。跑法：node --test scripts/release/*.test.js（make test-web 也会带上）
import test from 'node:test';
import assert from 'node:assert/strict';
import { buildManifest } from './update-manifest.js';

const v = '0.9.0';
const names = [`xPaste_${v}_aarch64.app.tar.gz`, `xPaste_${v}_x64.app.tar.gz`, `xPaste_${v}_x64-setup.exe`, `xPaste_${v}_aarch64.dmg`, `xPaste_${v}_x64.dmg`];
const files = names.map((name, i) => ({ name, sha256: 'a'.repeat(64), size: i + 1 }));
const sigs = { [names[0]]: ' sigA\n', [names[1]]: 'sigB', [names[2]]: 'sigW\n', [names[3]]: 'sigDA\n', [names[4]]: 'sigDX' };

test('五个文件、三个平台、别名与签名，每个文件都带签名', () => {
  const m = buildManifest({ version: v, notes: ' 修了几个问题\n', files, sigs });
  assert.equal(m.app, 'xpaste');
  assert.equal(m.version, '0.9.0');
  assert.equal('build' in m, false);
  assert.equal(m.notes, '修了几个问题');
  // 安装程序没有别名（首页 Windows 下载留在 GitHub）；更新包的签名在 assets，dmg 的在 files[].signature
  assert.deepEqual(m.files.map((f) => [f.name, f.alias, f.signature]), [
    [names[0], undefined, undefined], [names[1], undefined, undefined], [names[2], undefined, undefined],
    [names[3], 'xPaste_aarch64.dmg', 'sigDA'], [names[4], 'xPaste_x64.dmg', 'sigDX'],
  ]);
  assert.equal('alias' in m.files[2], false); // 没有别名就不写这个键
  assert.equal('signature' in m.files[0], false); // 更新包的签名只在 assets 里
  assert.deepEqual(m.assets, [
    { platform: 'darwin-aarch64', file: names[0], signature: 'sigA' },
    { platform: 'darwin-x86_64', file: names[1], signature: 'sigB' },
    { platform: 'windows-x86_64', file: names[2], signature: 'sigW' },
  ]);
});

test('缺文件、缺签名（含 dmg）、空签名、说明超长、版本号不对都报错', () => {
  assert.throws(() => buildManifest({ version: v, notes: '', files: files.slice(1), sigs }), /aarch64\.app\.tar\.gz/);
  assert.throws(() => buildManifest({ version: v, notes: '', files, sigs: { ...sigs, [names[2]]: undefined } }), /setup\.exe/);
  assert.throws(() => buildManifest({ version: v, notes: '', files, sigs: { ...sigs, [names[1]]: '  \n' } }), /x64\.app\.tar\.gz/);
  assert.throws(() => buildManifest({ version: v, notes: '', files, sigs: { ...sigs, [names[3]]: undefined } }), /aarch64\.dmg/);
  assert.throws(() => buildManifest({ version: v, notes: '', files, sigs: { ...sigs, [names[4]]: ' ' } }), /x64\.dmg/);
  assert.throws(() => buildManifest({ version: v, notes: '字'.repeat(4001), files, sigs }), /4000/);
  assert.doesNotThrow(() => buildManifest({ version: v, notes: '字'.repeat(4000), files, sigs }));
  assert.throws(() => buildManifest({ version: 'v0.9.0', notes: '', files, sigs }), /版本号/);
  assert.throws(() => buildManifest({ version: '0.9.0-beta.1', notes: '', files, sigs }), /版本号/);
});
