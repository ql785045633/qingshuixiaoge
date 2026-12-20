# 荃鼎 CAD 预览原型（Tauri 2 + React + Rust）

免费开源方案验证 STP 三维与 DWG/DXF 图纸在 Windows 桌面软件中的预览效果。

## 技术构成

- 桌面壳：Tauri 2，Rust 后端（`src-tauri/`）负责原生文件对话框、拖放路径读取
  （`read_file_bytes` 以原始字节返回，避免大文件 JSON 膨胀）、DXF 保存。
- 前端：React + TypeScript（`src/`），渲染引擎为命令式模块 `src/viewer.ts`。
- STP/IGES 解析：OpenCascade 的 WASM 版 occt-import-js（LGPL-2.1），在 Web Worker
  中解析，three.js（MIT）渲染；支持零件显隐、边线/线框、自动旋转、两点测距。
- DWG 解析：LibreDWG 的 WASM 版 @mlightcad/libredwg-web（GPL-3.0）在本机把 DWG
  转为 DXF，dxf-viewer（MPL-2.0，WebGL）渲染；支持图层开关、深/浅背景、
  保存转换后的 DXF。中文图纸文字用打包的思源黑体子集（GB2312，OFL）渲染。
- 全部离线本机解析，文件不上传。

## 已知短板（开源方案固有）

- DWG 只显示模型空间，图纸空间/布局/图框暂不显示；线型图案画成实线；
  标注以线性为主。还原度不如 ODA/HOOPS 等商业 SDK。
- STP 只剖分网格预览，不保留 B-Rep/PMI 语义；超大装配体受 WebView 内存限制。
- LibreDWG 为 GPL-3.0：公司内部使用无碍；对外分发闭源版需评估授权，
  或把 DWG 转换层换成 MIT 的 ACadSharp / 商业 SDK。

## 开发与构建

```bash
npm install
npm run dev          # 浏览器调试前端（http://localhost:1420）
npm run build        # 构建前端到 dist/
npm run tauri dev    # Tauri 桌面调试（需 Rust 工具链）
npm run tauri build  # 打包 Windows NSIS 安装包
```

Windows 安装包也可由 GitHub Actions 在线编译：
推送到 GitHub 后手动运行 `Build Windows` workflow，
在 Artifacts 下载 `quanding-cad-preview-windows`。

## 目录

- `src/` React 界面与渲染引擎、STP/DXF Worker
- `src-tauri/` Rust 后端与 Tauri 配置
- `public/wasm/` occt-import-js 与 LibreDWG 的 WASM
- `public/samples/` 示例 STP / DWG / DXF
- `public/fonts/` 中文子集字体
