// 发版时核对更新签名和 tauri.updater.conf.json 里的公钥是一对（私钥配错就在这里失败，别让用户收不到更新）。
// 用法：node scripts/release/verify-signature.js <文件> <文件.sig> <tauri.updater.conf.json>
// 格式：minisign。.sig 和公钥都是 base64 套着 minisign 文本；主签名是 ED25519 对 BLAKE2b-512(文件) 的签名（算法标记 "ED"）。
import { createHash, createPublicKey, verify } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const lines = (b64, what) => {
  const l = Buffer.from(String(b64).trim(), 'base64').toString().split('\n');
  if (l.length < 2 || !l[1].trim()) throw new Error(`${what}的内容不是 minisign 格式`);
  return l;
};
const SPKI = Buffer.from('302a300506032b6570032100', 'hex');

export function verifyUpdateSignature(data, sigB64, pubkeyB64) {
  const pub = Buffer.from(lines(pubkeyB64, '公钥')[1].trim(), 'base64'); // 'Ed' + 密钥 id(8) + 公钥(32)
  const sl = lines(sigB64, '签名');
  const sig = Buffer.from(sl[1].trim(), 'base64'); // 'ED' + 密钥 id(8) + 签名(64)
  if (pub.length !== 42 || sig.length !== 74) throw new Error('公钥或签名的长度不对');
  if (pub.toString('latin1', 0, 2) !== 'Ed') throw new Error('公钥的算法标记不是 Ed');
  if (sig.toString('latin1', 0, 2) !== 'ED') throw new Error('签名不是预哈希（ED）格式');
  if (!pub.subarray(2, 10).equals(sig.subarray(2, 10))) throw new Error('签名的密钥 id 和公钥对不上');
  const key = createPublicKey({ key: Buffer.concat([SPKI, pub.subarray(10)]), format: 'der', type: 'spki' });
  if (!verify(null, createHash('blake2b512').update(data).digest(), key, sig.subarray(10))) throw new Error('签名验不过');
  // trusted comment（带 version:）的全局签名：对 签名字节 + 注释文本
  const m = /^trusted comment: ?(.*)$/.exec(sl[2] ?? '');
  const g = Buffer.from((sl[3] ?? '').trim(), 'base64');
  if (!m || g.length !== 64 || !verify(null, Buffer.concat([sig.subarray(10), Buffer.from(m[1])]), key, g)) throw new Error('trusted comment 的签名验不过');
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [file, sig, conf] = process.argv.slice(2);
  try {
    verifyUpdateSignature(readFileSync(file), readFileSync(sig, 'utf8'), JSON.parse(readFileSync(conf, 'utf8')).plugins.updater.pubkey);
  } catch (e) {
    console.error(`${file}：${e.message}。TAURI_SIGNING_PRIVATE_KEY 和 tauri.updater.conf.json 里的公钥不是一对？`);
    process.exit(1);
  }
  console.log(`${file}：更新签名与公钥一致`);
}
