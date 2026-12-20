// 构建前准备二进制资源（仓库里只存文本，二进制以 base64 形式随源码走）：
// 1) wasm 直接从 npm 依赖里复制，保证与 JS glue 版本一致；
// 2) 字体子集、示例文件、图标从 assets-b64/ 解码还原到原路径。
import fs from 'node:fs';
import path from 'node:path';

const root = process.cwd();

const wasmCopies = [
  ['node_modules/occt-import-js/dist/occt-import-js.wasm', 'public/wasm/occt-import-js.wasm'],
  ['node_modules/@mlightcad/libredwg-web/wasm/libredwg-web.wasm', 'public/wasm/libredwg-web.wasm'],
];
for (const [src, dst] of wasmCopies) {
  if (!fs.existsSync(src)) {
    console.error('missing wasm in node_modules, run npm install first:', src);
    process.exit(1);
  }
  fs.mkdirSync(path.dirname(dst), { recursive: true });
  fs.copyFileSync(src, dst);
  console.log('wasm copied:', dst);
}

const b64Root = path.join(root, 'assets-b64');
function walk(dir) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) walk(full);
    else if (entry.name.endsWith('.b64')) {
      const rel = path.relative(b64Root, full).replace(/\.b64$/, '');
      const dst = path.join(root, rel);
      fs.mkdirSync(path.dirname(dst), { recursive: true });
      fs.writeFileSync(dst, Buffer.from(fs.readFileSync(full, 'utf8').replace(/\s/g, ''), 'base64'));
      console.log('asset decoded:', rel);
    }
  }
}
if (fs.existsSync(b64Root)) walk(b64Root);
