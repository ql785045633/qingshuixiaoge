// LibreDWG 的 wasm 已放在 public/wasm/ 并由 locateFile 指定加载，
// Vite 还会把 glue 代码引用的同名 wasm 再打包一份到 dist/assets，删掉重复份。
import fs from 'node:fs';
import path from 'node:path';

const assets = path.join(process.cwd(), 'dist', 'assets');
if (fs.existsSync(assets)) {
  for (const f of fs.readdirSync(assets)) {
    if (/^libredwg-web-.*\.wasm$/.test(f)) {
      fs.unlinkSync(path.join(assets, f));
      console.log('pruned duplicate wasm:', f);
    }
  }
}
