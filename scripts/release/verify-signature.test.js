// 更新签名核对的测试：现生成两把 Ed25519 密钥，按 minisign 预哈希格式签名。跑法：node --test scripts/release/*.test.js
import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash, generateKeyPairSync, sign } from 'node:crypto';
import { verifyUpdateSignature } from './verify-signature.js';

const b64 = (s) => Buffer.from(s).toString('base64');
function pair(id, algo = 'ED') {
  const { publicKey, privateKey } = generateKeyPairSync('ed25519');
  const raw = publicKey.export({ format: 'der', type: 'spki' }).subarray(-32);
  const idb = Buffer.alloc(8, id);
  return {
    pubkey: b64(`untrusted comment: p\n${Buffer.concat([Buffer.from('Ed'), idb, raw]).toString('base64')}\n`),
    signFile: (data) => { const sig = sign(null, createHash('blake2b512').update(data).digest(), privateKey); const gsig = sign(null, Buffer.concat([sig, Buffer.from('x')]), privateKey); return b64(`untrusted comment: s\n${Buffer.concat([Buffer.from(algo), idb, sig]).toString('base64')}\ntrusted comment: x\n${gsig.toString('base64')}\n`); },
  };
}
const a = pair(1), b = pair(2);

test('配对的签名通过，其他密钥的签名和被改过的文件都失败', () => {
  verifyUpdateSignature('data', a.signFile('data'), a.pubkey);
  assert.throws(() => verifyUpdateSignature('data', b.signFile('data'), a.pubkey), /密钥 id/);
  assert.throws(() => verifyUpdateSignature('data2', a.signFile('data'), a.pubkey), /验不过/);
});

test('旧版 Ed 签名、残缺输入、长度不对的公钥、trusted comment 被改都拒绝', () => {
  assert.throws(() => verifyUpdateSignature('data', pair(1, 'Ed').signFile('data'), a.pubkey), /预哈希/);
  for (const bad of ['', b64('one line'), b64('c\n\n')]) {
    assert.throws(() => verifyUpdateSignature('data', bad, a.pubkey), /minisign 格式/);
    assert.throws(() => verifyUpdateSignature('data', a.signFile('data'), bad), /minisign 格式/);
  }
  assert.throws(() => verifyUpdateSignature('data', a.signFile('data'), b64('c\nAAAA\n')), /长度/);
  const tampered = b64(Buffer.from(a.signFile('data'), 'base64').toString().replace('trusted comment: x', 'trusted comment: y'));
  assert.throws(() => verifyUpdateSignature('data', tampered, a.pubkey), /trusted comment/);
});
