# 荃鼎制造库存 ERP — Rust + GPUI 原生版 v0.1.0（原型验证）

现行生产版仍是 Go 网页模式（v2.2.5）。本版只验证 GPUI 路线能否在 Windows 打开并读现有数据，
**不写回生产数据，不要用它做生产录入。**

## 已实现
- 登录界面：读同目录 `qd_erp.db` 的 people 表，校验与 Go 版一致的密码哈希
  （`salt_hex:sha256(salt||password)_hex`）；没人设密码时直接进入（与 Go 版一致）。
- 主框架左侧导航 12 个模块；仪表台显示各集合条数；物料列表读 items 表
  （编码/名称/单位/物料组/类别/规格），搜索即时过滤，`uniform_list` 虚拟滚动（6137 条只渲染可见行）。
- 其余模块为占位页，明确标注未实现。
- 数据只读（rusqlite bundled，`SQLITE_OPEN_READ_ONLY`），不改 `qd_erp.db` 结构。
- 中文字体：嵌入鸿蒙黑体 `harmony.ttf`（约 8.5 MB，编译进 exe），启动时 `add_fonts` 加载，
  字体族 HarmonyOS Sans SC；加载失败回退系统字体。

## 构建
GPUI 0.3（2026-12-09 上 crates.io，Zed 出品，Windows 走 DirectX 11）+ gpui_platform 0.3。
Windows 构建需 MSVC 工具链与 Windows SDK（D3D11 shader 用 fxc 编译），
Linux 本机 mingw 交叉编译不可行，因此走 GitHub Actions `windows-latest`：

1. 把本目录推到 GitHub 仓库（需用户批准后再 push）。
2. Actions 里手动运行 `build-windows` 工作流（`.github/workflows/build.yml`）。
3. 下载 artifact `QD_ERP_GPUI_v0.1.0.zip`，解压后把 `QD_ERP_GPUI.exe`
   放到 Go 版 exe 同目录（与 `qd_erp.db` 同目录）双击运行。

本地开发：`cargo run`（Linux 需 Wayland/X11 与 Vulkan/wgpu 环境；
可用环境变量 `QD_ERP_DB=/path/qd_erp.db` 指定数据库）。

## 已验证 / 未验证
- 已验证：Linux `cargo check` 通过；`cargo check --target x86_64-pc-windows-gnu` 通过（Windows 代码路径类型检查）。
- 本机 mingw 交叉编译 exe 失败：`gpui_renderer_d3d11` 构建脚本需 Windows SDK 的 fxc 编译 D3D11 shader，
  Linux 无 fxc，因此 exe 必须走 GitHub Actions windows-latest（MSVC）编译，工作流已写好、未 push。
- 未验证：Windows 真机能否打开（此前 egui 版双击没反应、根因未证实，GPUI 版必须真机试）；
  中文输入法（IME）未接，登录姓名/搜索暂只能键盘输入英文数字与粘贴，中文搜索待接 gpui-component 输入框；
  未签名，SmartScreen 可能拦截，需「更多信息 → 仍要运行」。
