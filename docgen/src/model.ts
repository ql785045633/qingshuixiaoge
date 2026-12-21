// 荃鼎程序文件生成器 · 数据模型、模板与编号计算
// 与 Rust 后端 src-tauri/src/docx.rs 共用同一份 JSON 结构，改字段两边同步。

export type BlockKind = 'h1' | 'h2' | 'h3' | 'h4' | 'p' | 'list' | 'table' | 'note' | 'appendix' | 'flow' | 'sheet';

export type FlowShape = 'start' | 'process' | 'decision' | 'document' | 'end';
export interface FlowNode { id: string; shape: FlowShape; text: string; branch?: string; branchTarget?: string; w?: number; h?: number; xOff?: number; yOff?: number; }

export interface Block {
  id: string;
  kind: BlockKind;
  text: string;
  /** table 专用：表题（不含自动编号，如「规范性引用文件」） */
  caption?: string;
  /** table 专用：行列数据，第一行是表头 */
  rows?: string[][];
  /** list 专用：true 为数字列表，false 为圆点列表 */
  ordered?: boolean;
  /** 项目符号样式：paren/num/alpha/alphaParen/cn/roman/bullet/dash */
  listStyle?: string;
  /** flow 专用：流程图节点（纵向链，判断节点带右侧分支） */
  flow?: FlowNode[];
  /** table 专用：列宽比例（和为1）、行高(pt)、表宽(%) */
  colWidths?: number[];
  rowHeights?: number[];
  tableWidth?: number;
  /** sheet 专用：工作表名 */
  sheetName?: string;
  /** sheet/table 字体与字号(pt) */
  fontFamily?: string;
  fontSize?: number;
}

export interface PageSettings {
  marginTop: number; marginRight: number; marginBottom: number; marginLeft: number; // cm
  headerDist: number; footerDist: number; // cm，页眉/页脚距纸边
  headerSize: number; footerSize: number; // pt，页眉标题/页脚页码字号
}
export const defaultSettings = (): PageSettings => ({
  marginTop: 2, marginRight: 2, marginBottom: 2, marginLeft: 2,
  headerDist: 1.5, footerDist: 1.5, headerSize: 14, footerSize: 12,
});

export interface Revision {
  version: string;
  date: string;
  content: string;
  author: string;
}

export interface Meta {
  docNo: string;        // 文件编号，如 QD-QP-01 / QD-WI-010
  title: string;        // 文件名称（封面、页眉、文件名、文档属性全部取这里）
  docType: string;      // 程序文件 / 作业指导书 / 管理规范 / 记录表单
  version: string;
  department: string;   // 归口/制定部门
  effectiveDate: string;
  author: string;       // 编制
  reviewer: string;     // 审核
  approver: string;     // 批准
  company: string;
  companyEn: string;
  revisions: Revision[];
}

export interface StylePreset {
  id: string;
  name: string;
  bodyFont: string;
  headingFont: string;
  bodySize: number;     // pt
  h1Size: number;
  h2Size: number;
  h3Size: number;
  lineSpacing: number;  // 倍
  firstLineIndent: boolean;
}

// 样式固定为母版原样，不提供改版式选项（用户定版：除表格美化外不改模板设置）
export const STYLE_PRESETS: StylePreset[] = [
  {
    id: 'quanding', name: '荃鼎母版原样',
    bodyFont: 'MiSans', headingFont: 'MiSans Demibold',
    bodySize: 12, h1Size: 14, h2Size: 12, h3Size: 12,
    lineSpacing: 1, firstLineIndent: false,
  },
];

export interface RefEntry {
  id: string;
  code: string;   // 文件编号 / 文号，可空
  name: string;   // 文件名称（不带书名号）
  type: string;   // 程序文件 / 作业指导书 / 记录表单 / 法规标准
}

export interface DocModel {
  meta: Meta;
  styleId: string;
  blocks: Block[];
  settings?: PageSettings;
}

let seq = 0;
export const uid = () => `b${Date.now().toString(36)}${(seq++).toString(36)}`;

export const b = (kind: BlockKind, text = '', extra: Partial<Block> = {}): Block =>
  ({ id: uid(), kind, text, ...extra });

export const defaultMeta = (): Meta => ({
  docNo: 'QD-QP-',
  title: '',
  docType: '程序文件',
  version: '1.0',
  department: '品质部',
  effectiveDate: new Date().toISOString().slice(0, 10),
  author: '', reviewer: '', approver: '',
  company: '东莞市荃鼎医疗用品有限公司',
  companyEn: 'Dongguan Quanding Medical Supplies Co., Ltd',
  revisions: [{ version: '1.0', date: new Date().toISOString().slice(0, 10), content: '首次发布', author: '' }],
});

/** 引用文件库种子：荃鼎常用程序文件 + 常用法规，编号未知留空，用户在界面里补。 */
export const seedRefs = (): RefEntry[] => [
  ['QD-QM-01', '质量手册', '程序文件'],
  ['', '文件控制程序', '程序文件'],
  ['', '记录控制程序', '程序文件'],
  ['', '管理评审控制程序', '程序文件'],
  ['', '内部审核控制程序', '程序文件'],
  ['', '不合格品控制程序', '程序文件'],
  ['', '纠正和预防措施控制程序', '程序文件'],
  ['', '产品召回控制程序', '程序文件'],
  ['', '设计开发控制程序', '程序文件'],
  ['', '采购控制程序', '程序文件'],
  ['', '生产过程控制程序', '程序文件'],
  ['', '检验控制程序', '程序文件'],
  ['', '标识和可追溯性控制程序', '程序文件'],
  ['', '医疗器械唯一标识管理规范', '作业指导书'],
  ['QD-WI-010', '医疗器械标签校正检验规范', '作业指导书'],
  ['国务院令第739号', '医疗器械监督管理条例', '法规标准'],
  ['国家药监局2019年第66号公告', '医疗器械唯一标识系统规则', '法规标准'],
  ['GB/T 19001—2016', '质量管理体系 要求', '法规标准'],
  ['ISO 13485:2016', '医疗器械 质量管理体系 用于法规的要求', '法规标准'],
].map(([code, name, type]) => ({ id: uid(), code, name, type }));

// ---------- 模板：一键生成标准骨架 ----------

export interface Template {
  id: string;
  name: string;
  docType: string;
  docNoHint: string;
  make: () => Block[];
}

export const TEMPLATES: Template[] = [
  {
    id: 'qp', name: '程序文件（QP）', docType: '程序文件', docNoHint: 'QD-QP-',
    make: () => [
      b('h1', '目的'),
      b('p', '为……，特制定本程序。'),
      b('h1', '适用范围'),
      b('p', '本程序适用于……。'),
      b('h1', '职责'),
      b('h2', '品质部'),
      b('p', '负责……。'),
      b('h2', '相关部门'),
      b('p', '负责……。'),
      b('h1', '工作程序'),
      b('h2', '总则'),
      b('p', ''),
      b('h2', '实施步骤'),
      b('list', '第一步：\n第二步：\n第三步：', { ordered: true }),
      b('h2', '异常处理'),
      b('p', '出现异常时，按《不合格品控制程序》处理。'),
      b('h1', '相关文件'),
      b('p', '《文件控制程序》'),
      b('p', '《记录控制程序》'),
      b('h1', '记录表单'),
      b('table', '', { caption: '记录表单清单', rows: [['序号', '表单编号', '表单名称', '保存部门', '保存期限'], ['1', '', '', '', '']] }),
    ],
  },
  {
    id: 'wi', name: '作业指导书 / 规范（WI）', docType: '作业指导书', docNoHint: 'QD-WI-',
    make: () => [
      b('h1', '目的'),
      b('p', '本规范规定了……的技术要求、操作方法与判定规则。'),
      b('h1', '适用范围'),
      b('p', '本规范适用于……。'),
      b('h1', '规范性引用文件'),
      b('p', '下列文件中的条款通过本规范的引用而成为本规范的条款。凡是注日期的引用文件，仅注日期的版本适用；凡是不注日期的引用文件，其最新版本（包括所有的修改单）适用。'),
      b('table', '', { caption: '规范性引用文件', rows: [['序号', '文件编号／文号', '文件名称'], ['1', '', '']] }),
      b('h1', '术语和定义'),
      b('p', '下列术语和定义适用于本规范。'),
      b('h2', '术语一'),
      b('p', ''),
      b('h1', '职责'),
      b('h2', '生产部'),
      b('p', '负责……。'),
      b('h2', '品质部'),
      b('p', '负责……。'),
      b('h1', '要求'),
      b('h2', '作业前准备'),
      b('p', ''),
      b('h2', '作业步骤'),
      b('list', '（1）\n（2）\n（3）', { ordered: false }),
      b('h2', '检验与判定'),
      b('table', '', { caption: '检验项目、方法与判定基准', rows: [['序号', '检验项目', '判定基准', '检验方法与器具', '缺陷等级'], ['1', '', '', '', '']] }),
      b('h1', '记录与保存'),
      b('p', '本规范形成的记录须真实、及时、可追溯。记录保存期限不少于产品有效期满后2年，且自生产之日起不少于5年。'),
      b('h1', '相关文件'),
      b('p', '《文件控制程序》'),
      b('p', '《记录控制程序》'),
      b('appendix', '记录表'),
      b('table', '', { caption: '记录表', rows: [['记录项', '填写内容'], ['', ''], ['', '']] }),
    ],
  },
  {
    id: 'mgmt', name: '管理制度', docType: '管理制度', docNoHint: 'QD-GL-',
    make: () => [
      b('h1', '总则'),
      b('p', '为加强……管理，依据《文件控制程序》及公司有关规定，制定本制度。'),
      b('h1', '管理职责'),
      b('p', ''),
      b('h1', '管理内容'),
      b('h2', ''),
      b('p', ''),
      b('h1', '检查与考核'),
      b('p', ''),
      b('h1', '附则'),
      b('p', '本制度由归口部门负责解释，自生效之日起执行。'),
    ],
  },
  {
    id: 'blank', name: '空白文件', docType: '程序文件', docNoHint: 'QD-',
    make: () => [b('h1', ''), b('p', '')],
  },
];

// ---------- 编号计算：标题 1 / 1.1 / 1.1.1，附录 A/B，表 1 / 表 A.1 ----------

export interface Numbered {
  /** 标题编号或表编号，无编号为空串 */
  num: string;
}

export function computeNumbers(blocks: Block[]): Map<string, string> {
  const out = new Map<string, string>();
  const counters = [0, 0, 0, 0];
  let appendixIdx = -1;
  let tableCount = 0;
  let flowCount = 0;
  let appendixTableCount = 0;
  for (const blk of blocks) {
    if (blk.kind === 'appendix') {
      appendixIdx++;
      appendixTableCount = 0;
      out.set(blk.id, `附录${String.fromCharCode(65 + appendixIdx)}`);
    } else if (blk.kind.startsWith('h')) {
      const lvl = Number(blk.kind[1]) - 1;
      counters[lvl]++;
      for (let i = lvl + 1; i < 4; i++) counters[i] = 0;
      out.set(blk.id, counters.slice(0, lvl + 1).join('.'));
    } else if (blk.kind === 'flow') {
      flowCount++;
      out.set(blk.id, `图${flowCount}`);
    } else if (blk.kind === 'table' || blk.kind === 'sheet') {
      if (appendixIdx >= 0) {
        appendixTableCount++;
        out.set(blk.id, `表${String.fromCharCode(65 + appendixIdx)}.${appendixTableCount}`);
      } else {
        tableCount++;
        out.set(blk.id, `表${tableCount}`);
      }
    }
  }
  return out;
}

export const isHeading = (k: BlockKind) => k.startsWith('h') || k === 'appendix';
export const headingLevel = (k: BlockKind) => (k === 'appendix' ? 1 : Number(k[1] || 1));

/** 扫描正文里《…》引用的文件名称（去重、保序） */
export function scanCitations(blocks: Block[]): string[] {
  const seen: string[] = [];
  for (const blk of blocks) {
    const texts = [blk.text, ...(blk.rows ?? []).flat()];
    for (const t of texts) {
      for (const m of t.matchAll(/《([^》]{1,60})》/g)) {
        if (!seen.includes(m[1])) seen.push(m[1]);
      }
    }
  }
  return seen;
}


// ---------- Excel 公式计算：=SUM(A1:A3) / =A1+B1*2 / AVERAGE/MAX/MIN/COUNT ----------
export function colName(c: number): string {
  let n = c + 1, out = '';
  while (n > 0) { const m = (n - 1) % 26; out = String.fromCharCode(65 + m) + out; n = Math.floor((n - 1) / 26); }
  return out;
}
function cellRef(ref: string): [number, number] | null {
  const m = ref.match(/^\$?([A-Z]+)\$?(\d+)$/i);
  if (!m) return null;
  let c = 0;
  for (const ch of m[1].toUpperCase()) c = c * 26 + (ch.charCodeAt(0) - 64);
  return [Number(m[2]) - 1, c - 1];
}
export function evalCell(rows: string[][], r: number, c: number, seen = new Set<string>()): string {
  const raw = rows[r]?.[c] ?? '';
  if (!raw.startsWith('=')) return raw;
  const key = `${r},${c}`;
  if (seen.has(key)) return '#循环引用';
  seen.add(key);
  try {
    const val = evalFormula(raw.slice(1), rows, seen);
    return Number.isInteger(val) ? String(val) : String(Math.round(val * 10000) / 10000);
  } catch { return '#公式错误'; }
}
function numAt(rows: string[][], r: number, c: number, seen: Set<string>): number {
  const v = parseFloat(evalCell(rows, r, c, new Set(seen)));
  return Number.isNaN(v) ? 0 : v;
}
function evalFormula(expr: string, rows: string[][], seen: Set<string>): number {
  let i = 0;
  const peek = () => expr[i] ?? '';
  const parseExpr = (): number => {
    let v = parseTerm();
    while (peek() === '+' || peek() === '-') { const op = expr[i++]; const t = parseTerm(); v = op === '+' ? v + t : v - t; }
    return v;
  };
  const parseTerm = (): number => {
    let v = parseFactor();
    while (peek() === '*' || peek() === '/') { const op = expr[i++]; const t = parseFactor(); v = op === '*' ? v * t : v / t; }
    return v;
  };
  const parseFactor = (): number => {
    while (peek() === ' ') i++;
    if (peek() === '(') { i++; const v = parseExpr(); if (peek() === ')') i++; return v; }
    if (peek() === '-') { i++; return -parseFactor(); }
    const rest = expr.slice(i);
    const fn = rest.match(/^(SUM|AVERAGE|MAX|MIN|COUNT)\s*\(/i);
    if (fn) {
      i += fn[0].length;
      const vals: number[] = [];
      for (;;) {
        const range = expr.slice(i).match(/^\$?[A-Z]+\$?\d+\s*:\s*\$?[A-Z]+\$?\d+/i);
        if (range) {
          const [a, b] = range[0].split(':').map((x) => cellRef(x.trim())!);
          for (let r = Math.min(a[0], b[0]); r <= Math.max(a[0], b[0]); r++)
            for (let c = Math.min(a[1], b[1]); c <= Math.max(a[1], b[1]); c++)
              vals.push(numAt(rows, r, c, seen));
          i += range[0].length;
        } else vals.push(parseExpr());
        while (peek() === ' ') i++;
        if (peek() === ',') { i++; continue; }
        if (peek() === ')') i++;
        break;
      }
      const name = fn[1].toUpperCase();
      if (name === 'SUM') return vals.reduce((a, x) => a + x, 0);
      if (name === 'COUNT') return vals.length;
      if (name === 'MAX') return Math.max(...vals);
      if (name === 'MIN') return Math.min(...vals);
      return vals.reduce((a, x) => a + x, 0) / Math.max(1, vals.length);
    }
    const ref = rest.match(/^\$?[A-Z]+\$?\d+/i);
    if (ref && cellRef(ref[0])) {
      const [r, c] = cellRef(ref[0])!;
      i += ref[0].length;
      return numAt(rows, r, c, seen);
    }
    const num = rest.match(/^\d+(\.\d+)?/);
    if (num) { i += num[0].length; return parseFloat(num[0]); }
    throw new Error('bad formula');
  };
  const v = parseExpr();
  return v;
}

// ---------- 数据校验与迁移：旧版本/损坏数据不白屏，缺字段补默认，坏块剔除 ----------
const BLOCK_KINDS: BlockKind[] = ['h1', 'h2', 'h3', 'h4', 'p', 'list', 'table', 'note', 'appendix', 'flow', 'sheet'];
const str = (v: unknown, fallback = ''): string => (typeof v === 'string' ? v : fallback);
const numOrUndef = (v: unknown): number | undefined =>
  (typeof v === 'number' && Number.isFinite(v) ? v : undefined);

export function normalizeBlock(raw: unknown): Block | null {
  if (!raw || typeof raw !== 'object') return null;
  const r = raw as Record<string, unknown>;
  const kind = BLOCK_KINDS.includes(r.kind as BlockKind) ? (r.kind as BlockKind) : 'p';
  const rows = Array.isArray(r.rows)
    ? r.rows.filter(Array.isArray).map((row) => (row as unknown[]).map((c) => str(c)))
    : undefined;
  const flow = Array.isArray(r.flow)
    ? r.flow.filter((n) => n && typeof n === 'object').map((n) => {
        const f = n as Record<string, unknown>;
        const shapes: FlowShape[] = ['start', 'process', 'decision', 'document', 'end'];
        return {
          id: str(f.id) || uid(),
          shape: shapes.includes(f.shape as FlowShape) ? (f.shape as FlowShape) : 'process',
          text: str(f.text),
          branch: typeof f.branch === 'string' ? f.branch : undefined,
          branchTarget: typeof f.branchTarget === 'string' ? f.branchTarget : undefined,
          w: numOrUndef(f.w), h: numOrUndef(f.h),
          xOff: numOrUndef(f.xOff), yOff: numOrUndef(f.yOff),
        } as FlowNode;
      })
    : undefined;
  return {
    id: str(r.id) || uid(),
    kind,
    text: str(r.text),
    caption: typeof r.caption === 'string' ? r.caption : undefined,
    rows,
    ordered: typeof r.ordered === 'boolean' ? r.ordered : undefined,
    listStyle: typeof r.listStyle === 'string' ? r.listStyle : undefined,
    flow,
    colWidths: Array.isArray(r.colWidths)
      ? r.colWidths.map((x) => numOrUndef(x) ?? 0) : undefined,
    rowHeights: Array.isArray(r.rowHeights)
      ? r.rowHeights.map((x) => numOrUndef(x) ?? 0) : undefined,
    tableWidth: numOrUndef(r.tableWidth),
    sheetName: typeof r.sheetName === 'string' ? r.sheetName : undefined,
    fontFamily: typeof r.fontFamily === 'string' ? r.fontFamily : undefined,
    fontSize: numOrUndef(r.fontSize),
  };
}

export function normalizeDoc(raw: unknown): DocModel | null {
  if (!raw || typeof raw !== 'object') return null;
  const r = raw as Record<string, unknown>;
  if (!Array.isArray(r.blocks)) return null;
  const metaRaw = (r.meta && typeof r.meta === 'object')
    ? r.meta as Record<string, unknown> : {};
  const dm = defaultMeta();
  const meta: Meta = {
    docNo: str(metaRaw.docNo, dm.docNo),
    title: str(metaRaw.title),
    docType: str(metaRaw.docType, dm.docType),
    version: str(metaRaw.version, dm.version),
    department: str(metaRaw.department, dm.department),
    effectiveDate: str(metaRaw.effectiveDate, dm.effectiveDate),
    author: str(metaRaw.author),
    reviewer: str(metaRaw.reviewer),
    approver: str(metaRaw.approver),
    company: str(metaRaw.company, dm.company),
    companyEn: str(metaRaw.companyEn, dm.companyEn),
    revisions: Array.isArray(metaRaw.revisions)
      ? metaRaw.revisions.filter((x) => x && typeof x === 'object').map((x) => {
          const v = x as Record<string, unknown>;
          return {
            version: str(v.version), date: str(v.date),
            content: str(v.content), author: str(v.author),
          } as Revision;
        })
      : dm.revisions,
  };
  const seen = new Set<string>();
  const blocks = r.blocks
    .map(normalizeBlock)
    .filter((x): x is Block => !!x)
    .map((blk) => {
      if (seen.has(blk.id)) blk = { ...blk, id: uid() };
      seen.add(blk.id);
      return blk;
    });
  const settingsRaw = (r.settings && typeof r.settings === 'object')
    ? r.settings as Record<string, unknown> : null;
  const ds = defaultSettings();
  const settings: PageSettings | undefined = settingsRaw ? {
    marginTop: numOrUndef(settingsRaw.marginTop) ?? ds.marginTop,
    marginRight: numOrUndef(settingsRaw.marginRight) ?? ds.marginRight,
    marginBottom: numOrUndef(settingsRaw.marginBottom) ?? ds.marginBottom,
    marginLeft: numOrUndef(settingsRaw.marginLeft) ?? ds.marginLeft,
    headerDist: numOrUndef(settingsRaw.headerDist) ?? ds.headerDist,
    footerDist: numOrUndef(settingsRaw.footerDist) ?? ds.footerDist,
    headerSize: numOrUndef(settingsRaw.headerSize) ?? ds.headerSize,
    footerSize: numOrUndef(settingsRaw.footerSize) ?? ds.footerSize,
  } : undefined;
  return {
    meta,
    styleId: str(r.styleId, 'quanding'),
    blocks: blocks.length ? blocks : [b('h1', ''), b('p', '')],
    settings,
  };
}

export function normalizeRefs(raw: unknown): RefEntry[] | null {
  if (!Array.isArray(raw)) return null;
  return raw
    .filter((x) => x && typeof x === 'object')
    .map((x) => {
      const r = x as Record<string, unknown>;
      return {
        id: str(r.id) || uid(),
        code: str(r.code),
        name: str(r.name),
        type: str(r.type, '程序文件'),
      } as RefEntry;
    })
    .filter((r) => r.name.trim());
}
