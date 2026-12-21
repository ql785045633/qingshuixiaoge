// GitHub 快照推送只允许 UTF-8 文本，logo/图标以 base64 存放在 assets-b64/，
// 编译前运行本脚本还原成二进制文件（本地已有文件时不覆盖内容相同的文件）。
import { readFileSync, writeFileSync, mkdirSync, readdirSync, existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const targets = {
  'logo.png': ['src-tauri/assets/logo.png', 'public/logo.png'],
  'logo.svg': ['src-tauri/assets/logo.svg'],
  'icon.png': ['icon.png'],
  'template.docx': ['src-tauri/assets/template.docx'],
};
if (!existsSync(join(root, 'assets-b64'))) {
  console.log('assets-b64 not present, using existing binary assets');
  process.exit(0);
}
for (const f of readdirSync(join(root, 'assets-b64'))) {
  if (!f.endsWith('.b64')) continue;
  const rel = f.slice(0, -4).replaceAll('__', '/');
  const dests = targets[rel] ?? [`src-tauri/${rel}`];
  const bytes = Buffer.from(readFileSync(join(root, 'assets-b64', f), 'utf8').trim(), 'base64');
  for (const dest of dests) {
    const p = join(root, dest);
    mkdirSync(dirname(p), { recursive: true });
    if (!existsSync(p) || !readFileSync(p).equals(bytes)) writeFileSync(p, bytes);
  }
}
console.log('assets restored');
