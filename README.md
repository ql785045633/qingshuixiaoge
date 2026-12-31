# 荃鼎制造库存 ERP — Rust + GPUI 原生版 v0.2.0（只读版）

现行生产版仍是 Go 网页模式（v2.2.5）。本版只读接同目录 `qd_erp.db`，
**不写回生产数据，录入请继续用 Go 版。**

## 已实现
- 登录：读 people 表校验与 Go 版一致的密码哈希；没人设密码直接进入。
- 中文输入法：GPUI `EntityInputHandler` 手写 IME（组字 marked text、候选窗定位），
  登录姓名与各模块搜索框可输中文。
- 全模块只读列表 + 搜索 + 虚拟滚动：物料、仓库、批次、BOM、生产通知单、
  库存单据、库存结存（台账按物料×仓库×批次汇总）、库存台账（最近 500 条）、
  设备、基础信息（人员/客户切换）。固定列宽、超长截断，不显示金额。
- 数据只读（rusqlite bundled，`SQLITE_OPEN_READ_ONLY`）；字体微软雅黑。

## 构建
GPUI 0.3 + gpui_platform 0.3。Windows 构建需 MSVC + Windows SDK（fxc 编 D3D11 shader），
走 GitHub Actions `windows-latest`（workflow `build-erp-gpui`，push 到 `erp-gpui` 分支触发），
artifact `QD_ERP_GPUI_v0.1.0.zip` 内含 exe，放 Go 版同目录双击。
本地：`cargo check`；`QD_ERP_DB=/path/qd_erp.db` 可指定数据库。

## 已验证 / 未验证
- v0.1.0 已在用户 Win11 真机打开：中文正常、物料搜索可用；列漂移已在 v0.2.0 修（固定列宽）。
- v0.2.0 本地 cargo check 通过，Windows 真机待验证（IME 组字、各模块列表）。
- 未签名，SmartScreen 可能拦截，需「更多信息 → 仍要运行」。
