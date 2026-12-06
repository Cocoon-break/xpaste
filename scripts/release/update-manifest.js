// 生成发版清单 update-manifest.json（Issuance 上传、发布用）。
// 用法：node scripts/release/update-manifest.js <目录> <版本> <notes 文件>
// notes 来自 git 标签附注（CI 里取出写成文件传进来）。
// 只用 Node 内置模块：CI 的 release 任务跑在 ubuntu 自带的 Node 上，不装依赖。
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

// 五个发布文件，按输出顺序。每个都要有更新签名（<文件>.sig）：platform 有值的是更新包，签名放 assets；
// 其余（dmg）签名放 files[].signature。alias 是官网固定下载名；安装程序没有别名，首页 Windows 下载留在 GitHub
const FILES = [
  { name: (v) => `xPaste_${v}_aarch64.app.tar.gz`, platform: 'darwin-aarch64' },
  { name: (v) => `xPaste_${v}_x64.app.tar.gz`, platform: 'darwin-x86_64' },
  { name: (v) => `xPaste_${v}_x64-setup.exe`, platform: 'windows-x86_64' },
  { name: (v) => `xPaste_${v}_aarch64.dmg`, alias: 'xPaste_aarch64.dmg' },
  { name: (v) => `xPaste_${v}_x64.dmg`, alias: 'xPaste_x64.dmg' },
];
const NOTES_MAX = 4000;

export function buildManifest({ version, notes, files, sigs }) {
  if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error(`版本号 ${version} 不是 x.y.z`);
  const text = notes.trim();
  if ([...text].length > NOTES_MAX) throw new Error(`更新说明超过 ${NOTES_MAX} 字`);

  const outFiles = [];
  const assets = [];
  for (const spec of FILES) {
    const name = spec.name(version);
    const f = files.find((x) => x.name === name);
    if (!f) throw new Error(`缺少发布文件 ${name}`);
    const signature = (sigs[name] ?? '').trim();
    if (!signature) throw new Error(`缺少签名 ${name}.sig 或内容为空`);
    outFiles.push({
      name,
      sha256: f.sha256,
      size: f.size,
      ...(spec.alias && { alias: spec.alias }),
      ...(!spec.platform && { signature }),
    });
    if (spec.platform) assets.push({ platform: spec.platform, file: name, signature });
  }
  return { app: 'xpaste', version, notes: text, files: outFiles, assets };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [dir, version, notesFile] = process.argv.slice(2);
  if (!dir || !version || !notesFile) {
    console.error('用法：node update-manifest.js <目录> <版本> <notes 文件>');
    process.exit(2);
  }
  const files = [];
  const sigs = {};
  for (const spec of FILES) {
    const name = spec.name(version);
    const p = path.join(dir, name);
    if (fs.existsSync(p)) {
      files.push({ name, sha256: crypto.createHash('sha256').update(fs.readFileSync(p)).digest('hex'), size: fs.statSync(p).size });
    }
    if (fs.existsSync(`${p}.sig`)) sigs[name] = fs.readFileSync(`${p}.sig`, 'utf8');
  }
  const m = buildManifest({ version, notes: fs.readFileSync(notesFile, 'utf8'), files, sigs });
  fs.writeFileSync(path.join(dir, 'update-manifest.json'), JSON.stringify(m, null, 2));
  console.log(`update-manifest.json：${m.files.length} 个文件，${m.assets.length} 个平台`);
}
