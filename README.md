# 荃鼎制造库存 ERP — Rust + GPUI 原生版 v0.3.0（主数据可写）

与 Go 生产版（v2.2.5）**共用同一数据库 `qd_erp.db`，数据互通**。
交付 zip 内附种子数据库（6149 物料、人员、49 设备、演示 BOM/通知单、模板、仓库），
解压后 exe 与 `qd_erp.db` 同目录，**打开就能用**；已有数据库时不要覆盖。
同目录有 `qd_erp_seed.db` 且无 `qd_erp.db` 时，首次打开自动释放生成（已有库绝不覆盖）。

## 已实现
- 存储层对齐 Go 版：每集合一张表（主键 + JSON 行），保存事务内按哈希增量写变更行、
  删移除行；WAL + busy_timeout；写前每日备份 `backup/qd_erp_日期.db`。
- 并发安全：保存前比对库中哈希，Go 版改过数据则先刷新提示、不覆盖对方数据；
  数据库锁冲突给明确提示不崩。
- 主数据写操作：物料新建/编辑/停用（编码唯一不可改）、仓库新建/编辑、
  人员新建/编辑（设登录密码哈希、权限勾选、停用）、客户新建/编辑、
  设备新建/编辑 + 完成校准/保养推下次日期。表单下拉点选，不显示金额。
- 权限：登录人权限拦截写操作（同 Go 版规则），无权限按钮禁用并提示。
- 登录、IME 中文输入、全模块列表 + 搜索 + 虚拟滚动（同 v0.2.0）。
- BOM / 生产通知单 / 库存单据写操作下一批，界面标注只读；模板与导出仍在 Go 版。

## 构建
GPUI 0.3 + gpui_platform 0.3。Windows 构建需 MSVC + Windows SDK（fxc 编 D3D11 shader），
走 GitHub Actions `windows-latest`（workflow `build-erp-gpui`，push 到 `erp-gpui` 分支触发）。
种子数据库含公司数据，**不进公开仓库**，交付时在 zip 内与 exe 同目录附带。
本地：`cargo check`；`QD_ERP_DB=/path/qd_erp.db` 可指定数据库；
`QD_ERP_DB=<测试库副本> cargo test write_roundtrip` 验证写入/并发/备份。

## 已验证 / 未验证
- v0.1.0 已在用户 Win11 真机打开：中文正常、物料搜索可用。
- v0.3.0 本地 cargo check 与写入互通测试通过（见交付说明）；Windows 真机待验证。
- 未签名，SmartScreen 可能拦截，需「更多信息 → 仍要运行」。
