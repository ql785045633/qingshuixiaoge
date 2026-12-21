# 荃鼎程序文件生成器（Tauri 2 + Rust）

医疗器械质量管理体系（ISO 13485 / 107 号公告 / 七章体例）程序文件与表单的编写工具。
后端全部是 Rust，前端 React + TypeScript，界面跑在系统 WebView2 里，生成的 DOCX/PDF/Excel 由 Rust 直接写 OOXML 或调用本机 Word 转换，**不依赖 Python、不依赖 Office 以外的运行时**。

- 产品名：荃鼎程序文件生成器
- 版本：0.2.0（变更见 CHANGELOG.md）
- 主程序：`src-tauri/target/release/quanding-docgen.exe`
- 安装包：`src-tauri/target/release/bundle/nsis/荃鼎程序文件生成器_0.2.0_x64-setup.exe`

## 一、它能做什么

| 能力 | 说明 |
| --- | --- |
| 撰写程序文件 | A4 纸面所见即所得直接编辑：封面（含制定/审核/批准姓名、公司中英文名）、修订记录页、目录、页眉（文件编号/版本/部门）、页脚页码与导出 Word 一致；导出前必填校验 |
| 七章体例 | 目的 / 适用范围 / 职责 / 定义 / 工作程序 / 参考文件 / 使用表单，章名可识别同义写法 |
| 引用文件联动 | 正文写《名称》或编号，一键把「参考文件」章补齐；`《` 触发引用选择器 |
| 规则体检 | R01~R09 逐条核对，给 0~100 分，可逐条「修这条」或一键修复 |
| 条款库 | 107 号公告 15 章关键条 + ISO 13485 对照 + 七章体例要点，检索后插入正文 |
| 文档库 | 优先 exe 同目录 `library/`（不可写时退 `%APPDATA%\QuandingDocGen\library`）；自动保存草稿、覆盖/删除/破坏性操作前备份都在库内，撤销栈 50 步 |
| 导出 | DOCX（母版版式）、PDF（调本机 Word 更新目录域并导出带书签 PDF）、Excel（纯 Rust 写 xlsx） |
| 导入 | 导入已有 DOCX/XLSX 回到编辑器继续改 |

## 二、规则清单（体检依据）

规则口径来自《质量手册》《QD-ML-001 体系文件与表单总目录》以及本轮全套体例统一时确认的处理原则。

| 规则 | 内容 | 级别 | 可一键修 |
| --- | --- | --- | --- |
| R01 | 章节层级不得跳级；**编号父级必须存在（没有 4.1 就不可能有 4.1.1）**；编号段数与标题级别一致 | 错误 | 层级拉平 / 重排编号 |
| R02 | 程序文件七章体例齐全、顺序正确 | 建议 | — |
| R03 | **正文引用到的文件，「参考文件」章必须列出**（含表格里的引用） | 错误 | 补齐参考文件 |
| R04 | 表单一号一名、一名一号；题注里的编号与标准名称对不上即报 | 错误/建议 | 按标准名称归一 |
| R05 | 文件编号不带空格；版本写 A0/B0 或 1.0；编号前缀与文件类型匹配 | 建议 | 去空格 |
| R06 | 标题写成整句话（长句被误设成标题） | 建议 | 转为正文 |
| R07 | 一级章不能是空的 | 建议 | — |
| R08 | 「使用表单」表要有「表单编号 / 表单名称」两列，才能做一号一名校验 | 提示 | — |
| R09 | 章节内容过薄（目的 40 / 范围 30 / 职责 80 / 工作程序 600 / 使用表单 30 字） | 建议 | — |

一键修复动作共 6 类：`level`（跳级拉平）、`renumber`（按章节结构重排编号）、`demote`（长句标题转正文）、`refs`（补参考文件）、`forms`（表单编号/名称归一）、`space`（编号去空格）。

## 三、版式约定（与母版一致）

- 纸张 A4，页边距、页眉页脚位置全部取自 `src-tauri/assets/template.docx`，生成时只替换 `word/document.xml`、`word/header4.xml`、`word/footer4.xml`、`docProps/core.xml`。
- 标题样式 id：一级 `1`、二级 `21`、三级 `31`、四级 `4`；正文 `a8`。
- **标题里不要手打编号**：编号由母版标题样式的多级列表自动生成；即使用户在标题里写了「4.1」，生成时也会剥掉，否则目录会出现「4.1 4.1 设备采购与验收」。
- 标题样式基于 TOC1，会继承「右对齐点线制表位」。生成时给每个标题补左侧制表位并清除该点线位，避免三级标题渲染成「4.1.1……验收判定」。
- 表头底纹 `DCE9F5`、偶数行 `F4F8FC`；表格边框 `8FA5BB`（sz6）/ `B9C6D6`（sz4）。
- 附录走 `pageBreakBefore` + `numId=0`，标题为「附录A　xxx」。

## 四、自检（无界面）

```powershell
.\quanding-docgen.exe --selftest
```

断言式自检：体检/修复、封面字段进 DOCX、目录域自动更新、元数据清理逐项判定，失败退出码非 0，结果同时写临时目录 `qd_selftest.log`。

## 五、构建

```powershell
# 依赖：Node 18+、Rust 1.80+（MSVC）、WebView2 运行时、VS2022 Build Tools
npm ci
npm run build            # 前端 tsc + vite
npm run tauri build      # 出 EXE 与 NSIS 安装包（发布版 windows 子系统，无控制台黑窗）
```

cargo 源用官方 sparse（`~/.cargo/config.toml` 只留 `[net] git-fetch-with-cli = true`）；此前 rsproxy.cn 镜像会 504。

## 六、目录

```
QD程序文件生成器/
├─ src/                     前端
│  ├─ App.tsx               主界面、IPC 调用
│  ├─ model.ts              数据模型（DocModel / Block / Meta）
│  ├─ panels.tsx            规则体检、条款库、文档库三个面板
│  └─ styles.css
├─ src-tauri/
│  ├─ src/
│  │  ├─ lib.rs             命令注册 + 自检
│  │  ├─ docx.rs            母版套版生成 / 导入解析
│  │  ├─ rules.rs           规则引擎 R01~R09 + 一键修复
│  │  ├─ clauses.rs         条款库（内置 assets/clauses.json）
│  │  ├─ library.rs         本地文档库
│  │  ├─ pdf.rs             Word COM 导 PDF
│  │  └─ xlsx.rs            xlsx 读写
│  └─ assets/
│     ├─ template.docx      版式母版
│     └─ clauses.json       条款库数据
└─ dist/                    前端产物
```
