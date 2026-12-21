import { useEffect, useMemo, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  Block, BlockKind, DocModel, FlowNode, FlowShape, Meta, PageSettings, RefEntry, STYLE_PRESETS, TEMPLATES,
  b, colName, computeNumbers, defaultMeta, defaultSettings, evalCell, headingLevel, isHeading,
  normalizeBlock, normalizeDoc, normalizeRefs, scanCitations, seedRefs, uid,
} from './model';
import { RulesPanel, ClausesPanel, LibraryModal, Report } from './panels';

const inTauri = () => '__TAURI_INTERNALS__' in window;

function load<T>(key: string, fallback: () => T): T {
  try {
    const raw = localStorage.getItem(key);
    if (raw) return JSON.parse(raw) as T;
  } catch { /* ignore */ }
  return fallback();
}

export const LIST_STYLES: [string, string][] = [
  ['paren', '（1）（2）（3）'], ['num', '1. 2. 3.'], ['alpha', 'a. b. c.'],
  ['alphaParen', 'a) b) c)'], ['cn', '一、二、三、'], ['roman', 'i. ii. iii.'],
  ['bullet', '· 项目符号'], ['dash', '— 破折号'], ['arrow', '→ 箭头'],
  ['dot', '● 实心圆点'], ['circle', '○ 空心圆点'], ['star', '★ 星号'],
  ['starOutline', '☆ 空心星号'], ['check', '✓ 对勾'], ['diamond', '◆ 菱形'], ['square', '■ 方块'],
];
export function listPrefix(style: string | undefined, ordered: boolean | undefined, i: number): string {
  const cn = ['一','二','三','四','五','六','七','八','九','十','十一','十二','十三','十四','十五','十六','十七','十八','十九','二十'];
  const roman = ['i','ii','iii','iv','v','vi','vii','viii','ix','x','xi','xii','xiii','xiv','xv','xvi','xvii','xviii','xix','xx'];
  const alpha = String.fromCharCode(97 + (i % 26));
  switch (style ?? (ordered ? 'paren' : 'bullet')) {
    case 'num': return `${i + 1}.`;
    case 'alpha': return `${alpha}.`;
    case 'alphaParen': return `${alpha})`;
    case 'cn': return `${cn[i] ?? i + 1}、`;
    case 'roman': return `${roman[i] ?? i + 1}.`;
    case 'dash': return '—';
    case 'arrow': return '→';
    case 'dot': return '●';
    case 'circle': return '○';
    case 'star': return '★';
    case 'starOutline': return '☆';
    case 'check': return '✓';
    case 'diamond': return '◆';
    case 'square': return '■';
    case 'bullet': return '·';
    default: return `（${i + 1}）`;
  }
}

const KIND_LABEL: Record<BlockKind, string> = {
  h1: '一级标题', h2: '二级标题', h3: '三级标题', h4: '四级标题',
  p: '正文', list: '列表', table: '表格', note: '注释', appendix: '附录', flow: '流程图', sheet: 'Excel表',
};

export default function App() {
  const [doc, setDoc] = useState<DocModel>(() =>
    normalizeDoc(load<unknown>('qd-docgen-doc', () => null)) ?? {
      meta: { ...defaultMeta(), title: '文件控制程序', docNo: 'QD-QP-01' },
      styleId: 'quanding',
      blocks: TEMPLATES[0].make(),
    });
  const [refs, setRefs] = useState<RefEntry[]>(() =>
    normalizeRefs(load<unknown>('qd-docgen-refs', () => null)) ?? seedRefs());
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [zoom, setZoom] = useState(1);
  const [pages, setPages] = useState<{ id: string; rowStart?: number; rowEnd?: number }[][]>([]);
  const [toast, setToast] = useState('');
  const [picker, setPicker] = useState<{ blockId: string; mode: 'ref' | 'xref' } | null>(null);
  const [pickerQuery, setPickerQuery] = useState('');
  const [showTemplates, setShowTemplates] = useState(false);
  const [rightTab, setRightTab] = useState<'meta' | 'refs' | 'page' | 'rules' | 'clauses'>('meta');
  const [report, setReport] = useState<Report | null>(null);
  const [checking, setChecking] = useState(false);
  const [showLib, setShowLib] = useState(false);
  const [refQuery, setRefQuery] = useState('');
  const [newRef, setNewRef] = useState({ code: '', name: '', type: '程序文件' });
  const [backend, setBackend] = useState('');
  const [module, setModule] = useState<'word' | 'flow' | 'excel'>('word');
  const [flowBlk, setFlowBlk] = useState<Block>(() =>
    normalizeBlock(load<unknown>('qd-docgen-flow', () => null)) ?? ({
    id: uid(), kind: 'flow' as BlockKind, text: '', caption: '生产工艺流程图',
    flow: [
      { id: uid(), shape: 'start' as FlowShape, text: '开始' },
      { id: uid(), shape: 'process' as FlowShape, text: '工序一' },
      { id: uid(), shape: 'decision' as FlowShape, text: '检验合格？', branch: '返工处理' },
      { id: uid(), shape: 'process' as FlowShape, text: '工序二' },
      { id: uid(), shape: 'end' as FlowShape, text: '结束' },
    ],
  }));
  const [sheetBlk, setSheetBlk] = useState<Block>(() =>
    normalizeBlock(load<unknown>('qd-docgen-sheet', () => null)) ?? ({
    id: uid(), kind: 'sheet' as BlockKind, text: '', caption: 'Sheet1', sheetName: 'Sheet1',
    rows: [['序号', '项目', '数量', '单价', '金额'], ['1', '', '2', '12.5', '=C2*D2'],
      ['2', '', '3', '4', '=C3*D3'], ['', '合计', '', '', '=SUM(E2:E3)']],
  }));
  const blockEls = useRef(new Map<string, HTMLTextAreaElement | HTMLInputElement>());
  const blockWrapEls = useRef(new Map<string, HTMLDivElement>());
  const pendingFocus = useRef<string | null>(null);
  const pastRef = useRef<string[]>([]);
  const futureRef = useRef<string[]>([]);
  const lastSnapRef = useRef('');
  const [, setHistTick] = useState(0);
  const [draftReady, setDraftReady] = useState(() => !inTauri());
  const [savedAt, setSavedAt] = useState('');

  const numbers = useMemo(() => computeNumbers(doc.blocks), [doc.blocks]);
  const headings = doc.blocks.filter((x) => isHeading(x.kind));
  const style = STYLE_PRESETS.find((s) => s.id === doc.styleId) ?? STYLE_PRESETS[0];
  const settings: PageSettings = { ...defaultSettings(), ...(doc.settings ?? {}) };
  const setSettings = (patch: Partial<PageSettings>) =>
    setDoc((d) => ({ ...d, settings: { ...defaultSettings(), ...(d.settings ?? {}), ...patch } }));
  const cm = (v: number) => v * 37.8;
  const paperStyle: React.CSSProperties = {
    padding: `${cm(settings.marginTop)}px ${cm(settings.marginRight)}px ${cm(settings.marginBottom)}px ${cm(settings.marginLeft)}px`,
  };
  const citations = useMemo(() => scanCitations(doc.blocks), [doc.blocks]);
  const headingPage = useMemo(() => {
    const map = new Map<string, number>();
    pages.forEach((items, i) => items.forEach((it) => { if (!map.has(it.id)) map.set(it.id, i + 1); }));
    return map;
  }, [pages]);

  useEffect(() => {
    try {
      localStorage.setItem('qd-docgen-doc', JSON.stringify(doc));
      localStorage.setItem('qd-docgen-refs', JSON.stringify(refs));
      localStorage.setItem('qd-docgen-flow', JSON.stringify(flowBlk));
      localStorage.setItem('qd-docgen-sheet', JSON.stringify(sheetBlk));
    } catch { /* 缓存写满不影响文件草稿 */ }
  }, [doc, refs, flowBlk, sheetBlk]);

  // 撤销/重做：文档快照栈（输入合并 700ms 记一步，最多 50 步）
  useEffect(() => {
    const t = window.setTimeout(() => {
      const cur = JSON.stringify({ doc, refs });
      if (!lastSnapRef.current) { lastSnapRef.current = cur; return; }
      if (cur !== lastSnapRef.current) {
        pastRef.current.push(lastSnapRef.current);
        if (pastRef.current.length > 50) pastRef.current.shift();
        futureRef.current = [];
        lastSnapRef.current = cur;
        setHistTick((x) => x + 1);
      }
    }, 700);
    return () => window.clearTimeout(t);
  }, [doc, refs]);

  const applySnapshot = (snap: string) => {
    try {
      const parsed = JSON.parse(snap) as { doc: unknown; refs: unknown };
      const nd = normalizeDoc(parsed.doc);
      if (nd) setDoc(nd);
      const nr = normalizeRefs(parsed.refs);
      if (nr) setRefs(nr);
      lastSnapRef.current = snap;
      setReport(null);
      setHistTick((x) => x + 1);
    } catch { /* 快照损坏忽略 */ }
  };
  const undo = () => {
    const prev = pastRef.current.pop();
    if (!prev) { say('没有可撤销的步骤'); return; }
    futureRef.current.push(JSON.stringify({ doc, refs }));
    applySnapshot(prev);
    say('已撤销');
  };
  const redo = () => {
    const next = futureRef.current.pop();
    if (!next) { say('没有可重做的步骤'); return; }
    pastRef.current.push(JSON.stringify({ doc, refs }));
    applySnapshot(next);
    say('已重做');
  };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey)) return;
      const t = e.target as HTMLElement | null;
      const editable = !!t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA'
        || t.tagName === 'SELECT' || t.isContentEditable);
      if (editable) return; // 输入框内用原生文字撤销
      const k = e.key.toLowerCase();
      if (k === 'z' && !e.shiftKey) { e.preventDefault(); undo(); }
      else if ((k === 'z' && e.shiftKey) || k === 'y') { e.preventDefault(); redo(); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  // 自动保存落文件草稿（文档库 .autosave/draft.json），随文件夹搬移；localStorage 只作缓存
  useEffect(() => {
    if (!inTauri()) return;
    invoke<string | null>('draft_load').then((raw) => {
      if (raw) {
        try {
          const parsed = JSON.parse(raw) as {
            savedAt?: number; doc: unknown; refs: unknown; flowBlk: unknown; sheetBlk: unknown;
          };
          const nd = normalizeDoc(parsed.doc);
          if (nd) {
            setDoc(nd);
            const nr = normalizeRefs(parsed.refs);
            if (nr) setRefs(nr);
            const nf = normalizeBlock(parsed.flowBlk);
            if (nf) setFlowBlk(nf);
            const ns = normalizeBlock(parsed.sheetBlk);
            if (ns) setSheetBlk(ns);
            pastRef.current = [];
            futureRef.current = [];
            lastSnapRef.current = '';
            if (parsed.savedAt) {
              setSavedAt(new Date(parsed.savedAt).toLocaleTimeString('zh-CN', { hour12: false }));
            }
          }
        } catch { /* 草稿损坏则用本机缓存 */ }
      }
    }).catch(() => undefined).finally(() => setDraftReady(true));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  useEffect(() => {
    if (!draftReady || !inTauri()) return;
    const t = window.setTimeout(() => {
      const now = Date.now();
      invoke('draft_save', {
        content: JSON.stringify({ savedAt: now, doc, refs, flowBlk, sheetBlk }),
      }).then(() => setSavedAt(
        new Date(now).toLocaleTimeString('zh-CN', { hour12: false }),
      )).catch(() => undefined);
    }, 1000);
    return () => window.clearTimeout(t);
  }, [doc, refs, flowBlk, sheetBlk, draftReady]);

  /** 破坏性操作前把当前文档快照进文档库 .backup */
  const backupSnapshot = async (label: string) => {
    if (!inTauri()) return;
    try {
      await invoke('backup_snapshot', {
        content: JSON.stringify({ doc, refs }, null, 2), label,
      });
    } catch { /* 备份失败不阻断操作 */ }
  };
  useEffect(() => {
    if (inTauri()) invoke<string>('backend_info').then(setBackend).catch(() => setBackend(''));
  }, []);
  useEffect(() => {
    if (pendingFocus.current) {
      const el = blockEls.current.get(pendingFocus.current);
      if (el) { el.focus(); el.scrollIntoView({ block: 'center', behavior: 'smooth' }); }
      pendingFocus.current = null;
    }
  }, [doc.blocks]);

  // 所见即所得分页：按纸面实际高度分到 A4 页；Excel 表行数多时自动跨页分页
  useEffect(() => {
    const raf = requestAnimationFrame(() => {
      const st = { ...defaultSettings(), ...(doc.settings ?? {}) };
      const CONTENT_H = 1123 - (st.marginTop + st.marginBottom) * 37.8 - 70;
      const measure = (id: string) => {
        const el = blockWrapEls.current.get(id);
        if (!el) return 34;
        let h = el.offsetHeight;
        const inner = el.firstElementChild as HTMLElement | null;
        if (inner) {
          const cs = getComputedStyle(inner);
          h += parseFloat(cs.marginTop) + parseFloat(cs.marginBottom);
        }
        return h + 4;
      };
      type Item = { id: string; rowStart?: number; rowEnd?: number };
      const result: Item[][] = [];
      let cur: Item[] = []; let used = 0;
      const newPage = () => { result.push(cur); cur = []; used = 0; };
      doc.blocks.forEach((blk, i) => {
        if (blk.kind === 'sheet') {
          const rows = blk.rows ?? [];
          const rowPx = (r: number) => (blk.rowHeights?.[r] ?? 21) * 1.333 + 2;
          let r = 0;
          while (r < rows.length) {
            const headH = r === 0 ? 86 : 30; // 表题+工具+列标 / 续页列标
            let avail = CONTENT_H - used - headH;
            if (avail < rowPx(r) && cur.length) { newPage(); continue; }
            const start = r;
            while (r < rows.length && avail >= rowPx(r)) { avail -= rowPx(r); r++; }
            if (r === start) r++; // 至少一行
            cur.push({ id: blk.id, rowStart: start, rowEnd: r });
            used = CONTENT_H - avail;
            if (r < rows.length) newPage();
          }
          return;
        }
        const h = measure(blk.id);
        const nextH = i + 1 < doc.blocks.length
          ? measure(doc.blocks[i + 1].id) : 0;
        const keepNext = isHeading(blk.kind) ? Math.min(nextH, 60) : 0;
        if (cur.length && (blk.kind === 'appendix' || used + h + keepNext > CONTENT_H)) newPage();
        cur.push({ id: blk.id }); used += h;
      });
      if (cur.length || !result.length) result.push(cur);
      setPages((old) => (JSON.stringify(old) === JSON.stringify(result) ? old : result));
    });
    return () => cancelAnimationFrame(raf);
  }, [doc.blocks, doc.meta, doc.settings, zoom]);

  const say = (msg: string) => { setToast(msg); window.setTimeout(() => setToast(''), 4200); };
  const setMeta = (patch: Partial<Meta>) => setDoc((d) => ({ ...d, meta: { ...d.meta, ...patch } }));
  const setBlocks = (blocks: Block[]) => setDoc((d) => ({ ...d, blocks }));
  const patchBlock = (id: string, patch: Partial<Block>) =>
    setBlocks(doc.blocks.map((x) => (x.id === id ? { ...x, ...patch } : x)));

  const insertAfter = (afterId: string | null, blk: Block) => {
    const idx = afterId ? doc.blocks.findIndex((x) => x.id === afterId) : doc.blocks.length - 1;
    const next = [...doc.blocks];
    next.splice(idx + 1, 0, blk);
    setBlocks(next);
    setSelectedId(blk.id);
    pendingFocus.current = blk.id;
  };
  const quickAdd = (kind: BlockKind) => {
    const extra: Partial<Block> = kind === 'table'
      ? { caption: '', rows: [['序号', '项目', '要求'], ['1', '', '']] }
      : kind === 'sheet' ? { caption: '数据表', sheetName: 'Sheet1', rows: [
          ['序号', '项目', '数量', '单价', '金额'],
          ['1', '', '0', '0', '=C2*D2'],
          ['2', '', '0', '0', '=C3*D3'],
          ['', '合计', '', '', '=SUM(E2:E3)'],
        ] }
      : kind === 'list' ? { ordered: false }
      : kind === 'flow' ? { caption: '工作流程图', flow: [
          { id: uid(), shape: 'start' as FlowShape, text: '开始' },
          { id: uid(), shape: 'process' as FlowShape, text: '工序一' },
          { id: uid(), shape: 'decision' as FlowShape, text: '检验合格？', branch: '返工处理' },
          { id: uid(), shape: 'process' as FlowShape, text: '工序二' },
          { id: uid(), shape: 'end' as FlowShape, text: '结束' },
        ] } : {};
    insertAfter(selectedId, b(kind, '', extra));
  };
  const removeBlock = (id: string) => setBlocks(doc.blocks.filter((x) => x.id !== id));
  const moveBlock = (id: string, dir: -1 | 1) => {
    const i = doc.blocks.findIndex((x) => x.id === id);
    const j = i + dir;
    if (i < 0 || j < 0 || j >= doc.blocks.length) return;
    const next = [...doc.blocks];
    [next[i], next[j]] = [next[j], next[i]];
    setBlocks(next);
  };
  const setKind = (id: string, kind: BlockKind) => patchBlock(id, { kind });
  const promote = (blk: Block, dir: -1 | 1) => {
    if (!isHeading(blk.kind) || blk.kind === 'appendix') return;
    const lvl = Math.min(4, Math.max(1, headingLevel(blk.kind) + dir));
    setKind(blk.id, `h${lvl}` as BlockKind);
  };

  /** 在指定块光标处插入文本；块尾是未闭合的《时替换它 */
  const insertText = (blockId: string, text: string) => {
    const blk = doc.blocks.find((x) => x.id === blockId);
    if (!blk) return;
    const el = blockEls.current.get(blockId);
    let next: string;
    if (blk.text.endsWith('《') && text.startsWith('《')) {
      next = blk.text.slice(0, -1) + text;
    } else if (el && typeof el.selectionStart === 'number') {
      const pos = el.selectionStart;
      next = blk.text.slice(0, pos) + text + blk.text.slice(pos);
    } else {
      next = blk.text + text;
    }
    patchBlock(blockId, { text: next });
    pendingFocus.current = blockId;
  };

  const insertRef = (blockId: string, r: RefEntry) =>
    insertText(blockId, r.code ? `《${r.name}》（${r.code}）` : `《${r.name}》`);

  /** 同步「相关文件」章：正文引用了哪些文件，自动列全 */
  const syncRelated = () => {
    void backupSnapshot('sync-related');
    const names = citations.filter((n) => n !== doc.meta.title);
    if (!names.length) { say('正文里还没有《…》引用，先在正文里引用文件再同步'); return; }
    const lines = names.map((n) => {
      const r = refs.find((x) => x.name === n);
      return b('p', r?.code ? `《${n}》（${r.code}）` : `《${n}》`);
    });
    const idx = doc.blocks.findIndex((x) => x.kind === 'h1' && x.text.trim() === '相关文件');
    if (idx < 0) {
      setBlocks([...doc.blocks, b('h1', '相关文件'), ...lines]);
    } else {
      let end = idx + 1;
      while (end < doc.blocks.length && !isHeading(doc.blocks[end].kind)) end++;
      setBlocks([...doc.blocks.slice(0, idx + 1), ...lines, ...doc.blocks.slice(end)]);
    }
    say(`相关文件已同步：共 ${names.length} 个引用文件`);
  };

  /** 按正文引用（或引用库）生成规范性引用文件表，插入到当前块之后 */
  const insertRefTable = () => {
    const matched = citations
      .map((n) => refs.find((r) => r.name === n))
      .filter((r): r is RefEntry => !!r);
    const raw = matched.length ? matched : refs.filter((r) => r.code);
    const source = raw.filter((r, i) => raw.findIndex((x) => x.name === r.name) === i); // 一个条目只列一个引用文件
    if (!source.length) { say('引用库里还没有带编号的文件，先在右侧引用库添加'); return; }
    const rows = [['序号', '文件编号／文号', '文件名称'],
      ...source.map((r, i) => [String(i + 1), r.code, `《${r.name}》`])];
    insertAfter(selectedId, b('table', '', { caption: '规范性引用文件', rows }));
    say(`已插入引用文件表（${source.length} 条）`);
  };

  const newFromTemplate = (tplId: string) => {
    const tpl = TEMPLATES.find((t) => t.id === tplId)!;
    if (!window.confirm(`新建「${tpl.name}」？当前文档会先自动备份到文档库 .backup，也可撤销恢复。`)) return;
    void backupSnapshot('new-template');
    setDoc({
      meta: { ...defaultMeta(), docType: tpl.docType, docNo: tpl.docNoHint, title: '' },
      styleId: doc.styleId,
      blocks: tpl.make(),
    });
    setShowTemplates(false);
    setRightTab('meta');
    say(`已生成${tpl.name}骨架，在右侧填文件编号和名称`);
  };

  const validateMeta = (): boolean => {
    const m = doc.meta;
    const missing = [
      !m.title.trim() && '文件名称', !m.docNo.trim() && '文件编号',
      !m.version.trim() && '版本', !m.department.trim() && '归口部门',
      !m.effectiveDate.trim() && '生效日期',
    ].filter(Boolean) as string[];
    if (missing.length) {
      say(`导出前请先填写：${missing.join('、')}（右侧文件信息）`);
      setRightTab('meta');
      return false;
    }
    if (/\s/.test(m.docNo)) { say('文件编号不能带空格'); setRightTab('meta'); return false; }
    if (!/^\d{4}[-.]\d{1,2}[-.]\d{1,2}$/.test(m.effectiveDate.trim())) {
      say('生效日期格式应为 YYYY-MM-DD'); setRightTab('meta'); return false;
    }
    return true;
  };

  const exportDocx = async () => {
    if (!validateMeta()) return;
    if (!inTauri()) { say('生成 DOCX 需要在桌面版里运行（Rust 后端生成）；当前是浏览器预览，只能看纸面效果'); return; }
    try {
      const path = await invoke<string | null>('export_docx', { model: doc, style });
      if (path) say(`已生成：${path}`);
    } catch (e) { say(`生成失败：${e}`); }
  };
  const saveProject = async () => {
    const payload = JSON.stringify({ doc, refs }, null, 2);
    if (!inTauri()) {
      const a = document.createElement('a');
      a.href = URL.createObjectURL(new Blob([payload], { type: 'application/json' }));
      a.download = `${doc.meta.docNo || '程序文件'}_${doc.meta.title || '未命名'}.qdproj.json`;
      a.click();
      return;
    }
    try {
      const name = `${doc.meta.docNo} ${doc.meta.title}.qdproj.json`.trim();
      const path = await invoke<string | null>('save_project', { content: payload, fileName: name });
      if (path) say(`项目已保存：${path}`);
    } catch (e) { say(`保存失败：${e}`); }
  };
  const openProject = async () => {
    if (!inTauri()) { say('打开项目请用桌面版'); return; }
    try {
      const raw = await invoke<string | null>('open_project');
      if (!raw) return;
      const parsed = JSON.parse(raw) as { doc: unknown; refs?: unknown };
      const nd = normalizeDoc(parsed.doc);
      if (!nd) { say('打开失败：不是有效的生成器项目文件'); return; }
      await backupSnapshot('open-project');
      setDoc(nd);
      const nr = normalizeRefs(parsed.refs);
      if (nr) setRefs(nr);
      setReport(null);
      say('项目已打开（打开前的文档已备份，可撤销恢复）');
    } catch (e) { say(`打开失败：${e}`); }
  };
  const importDocx = async () => {
    if (!inTauri()) { say('导入 DOCX 请用桌面版（Rust 解析）'); return; }
    try {
      const importedRaw = await invoke<unknown>('import_docx');
      const imported = normalizeDoc(importedRaw);
      if (!imported) return;
      await backupSnapshot('import-docx');
      setDoc({ ...imported, styleId: doc.styleId });
      setReport(null);
      say(`已导入《${imported.meta.title}》，共 ${imported.blocks.length} 个块，检查标题层级后即可重新生成`);
    } catch (e) { say(`导入失败：${e}`); }
  };

  const exportXlsx = async (blk: Block) => {
    if (!inTauri()) { say('导出 Excel 需要在桌面版里运行'); return; }
    try {
      const path = await invoke<string | null>('export_xlsx', { block: blk });
      if (path) say(`Excel 已导出：${path}`);
    } catch (e) { say(`导出失败：${e}`); }
  };
  const importXlsx = async () => {
    if (!inTauri()) { say('导入 Excel 请用桌面版'); return; }
    try {
      const blk = await invoke<Block | null>('import_xlsx');
      if (!blk) return;
      insertAfter(selectedId, { ...blk, id: uid() });
      say(`已导入 Excel「${blk.sheetName || blk.caption}」，可在纸面上调整后导出`);
    } catch (e) { say(`导入失败：${e}`); }
  };

  // ---------- 规则体检与一键修复 ----------
  const runCheck = async () => {
    if (!inTauri()) { say('规则体检要在桌面版里运行（Rust 规则引擎）'); return; }
    setChecking(true);
    try {
      const r = await invoke<Report>('check_rules', { model: doc });
      setReport(r);
      setRightTab('rules');
      say(`体检完成：必改 ${r.errors} · 建议 ${r.warns} · 提示 ${r.infos} · 得分 ${r.score}`);
    } catch (e) { say(`体检失败：${e}`); } finally { setChecking(false); }
  };
  const applyFix = async (fix?: string) => {
    if (!inTauri()) { say('一键修复要在桌面版里运行'); return; }
    await backupSnapshot('autofix');
    setChecking(true);
    try {
      const res = await invoke<[DocModel, number]>('autofix_doc', { model: doc, fixes: fix ? [fix] : ['all'] });
      const next = res[0]; const n = res[1];
      setDoc(next);
      const r = await invoke<Report>('check_rules', { model: next });
      setReport(r);
      setRightTab('rules');
      say(n ? `已修复 ${n} 处，剩余必改 ${r.errors} 条` : '没有可自动修复的条目');
    } catch (e) { say(`修复失败：${e}`); } finally { setChecking(false); }
  };
  const locateIssue = (blockId: string) => {
    setSelectedId(blockId);
    const el = blockWrapEls.current.get(blockId);
    if (el) el.scrollIntoView({ block: 'center', behavior: 'smooth' });
  };
  const insertClause = (text: string) => {
    const target = selectedId && doc.blocks.some((x) => x.id === selectedId) ? selectedId : null;
    if (target) insertText(target, text);
    else { setBlocks([...doc.blocks, b('p', text)]); say('已把要点追加到文末，再拖到合适的位置'); }
  };

  // ---------- 导出 PDF（Word COM）与本地文档库 ----------
  const exportPdf = async () => {
    if (!validateMeta()) return;
    if (!inTauri()) { say('导出 PDF 要在桌面版里运行'); return; }
    try {
      setChecking(true);
      const path = await invoke<string | null>('export_pdf', { model: doc, style });
      if (path) say(`PDF 已导出：${path}`);
    } catch (e) { say(`${e}`); } finally { setChecking(false); }
  };
  const saveToLibrary = async () => {
    if (!inTauri()) { say('文档库只在桌面版可用'); return; }
    const payload = JSON.stringify({ doc, refs }, null, 2);
    const name = `${doc.meta.docNo} ${doc.meta.title}`.trim() || '未命名文件';
    try {
      await invoke<string>('library_save', { content: payload, fileName: name });
      say('已存入本地文档库');
    } catch (e) { say(`入库失败：${e}`); }
  };
  const openFromLibrary = async (raw: string) => {
    try {
      const parsed = JSON.parse(raw) as { doc: unknown; refs?: unknown };
      const nd = normalizeDoc(parsed.doc);
      if (!nd) { say('这个文件不是生成器项目'); return; }
      await backupSnapshot('open-library');
      setDoc({ ...nd, styleId: doc.styleId });
      const nr = normalizeRefs(parsed.refs);
      if (nr) setRefs(nr);
      setReport(null);
      say(`已打开《${nd.meta.title || '未命名'}》（打开前已备份），建议先跑一次规则体检`);
    } catch (e) { say(`打开失败：${e}`); }
  };

  const onBlockKey = (e: React.KeyboardEvent, blk: Block) => {    if (e.ctrlKey && ['1', '2', '3', '4'].includes(e.key)) {
      e.preventDefault(); setKind(blk.id, `h${e.key}` as BlockKind); return;
    }
    if (e.ctrlKey && e.key === '0') { e.preventDefault(); setKind(blk.id, 'p'); return; }
    if (e.key === 'Tab' && isHeading(blk.kind)) {
      e.preventDefault(); promote(blk, e.shiftKey ? -1 : 1); return;
    }
    if (e.key === 'Enter' && isHeading(blk.kind) && !e.shiftKey) {
      e.preventDefault(); insertAfter(blk.id, b('p', '')); return;
    }
    if (e.key === 'Enter' && e.ctrlKey) {
      e.preventDefault();
      insertAfter(blk.id, b(isHeading(blk.kind) ? blk.kind : 'p', ''));
    }
  };
  const onBlockChange = (blk: Block, text: string) => {
    patchBlock(blk.id, { text });
    if (text.endsWith('《')) { setPicker({ blockId: blk.id, mode: 'ref' }); setPickerQuery(''); }
  };

  const pickerRefs = refs.filter((r) =>
    !pickerQuery || r.name.includes(pickerQuery) || r.code.toLowerCase().includes(pickerQuery.toLowerCase()));
  const pickerHeadings = headings.filter((h) =>
    !pickerQuery || h.text.includes(pickerQuery));

  return (
    <div className="app">
      <header className="topbar">
        <img src="./logo.png" alt="" className="logo" />
        <div className="brand">
          <strong>荃鼎程序文件生成器</strong>
          <span>{backend ? `Rust 后端已连接 · ${backend}` : 'Tauri 2 + React + Rust'}</span>
        </div>
        <nav className="module-tabs">
          {([['word', 'Word 模块'], ['flow', '流程图模块'], ['excel', 'Excel 模块']] as const).map(([m, label]) => (
            <button key={m} className={module === m ? 'on' : ''} onClick={() => setModule(m)}>{label}</button>
          ))}
        </nav>
        <div className="top-actions">
          <div className="menu-wrap">
            <button onClick={() => setShowTemplates(!showTemplates)}>新建 ▾</button>
            {showTemplates && (
              <div className="menu">
                {TEMPLATES.map((t) => (
                  <button key={t.id} onClick={() => newFromTemplate(t.id)}>{t.name}</button>
                ))}
              </div>
            )}
          </div>
          <button onClick={importDocx}>导入 DOCX</button>
          <button onClick={importXlsx}>导入 Excel</button>
          <button onClick={openProject}>打开项目</button>
          <button onClick={saveProject}>保存项目</button>
          <button onClick={() => setShowLib(true)}>文档库</button>
          <button onClick={undo} disabled={!pastRef.current.length} title="撤销（Ctrl+Z，输入框外）">撤销</button>
          <button onClick={redo} disabled={!futureRef.current.length} title="重做（Ctrl+Y，输入框外）">重做</button>
          <button onClick={runCheck}>规则体检</button>
          <span className="zoom-ctl">
            <button onClick={() => setZoom((z) => Math.max(0.6, +(z - 0.1).toFixed(2)))}>－</button>
            <span>{Math.round(zoom * 100)}%</span>
            <button onClick={() => setZoom((z) => Math.min(1.4, +(z + 0.1).toFixed(2)))}>＋</button>
          </span>
          <button className="primary" onClick={exportDocx}>生成 DOCX</button>
          <button onClick={exportPdf}>导出 PDF</button>
        </div>
      </header>

      {module === 'word' && <>
      <div className="quickbar">
        <span className="qb-label">快速插入（在选中块之后）：</span>
        {(['h1', 'h2', 'h3', 'h4', 'p', 'list', 'table', 'flow', 'sheet', 'note', 'appendix'] as BlockKind[]).map((k) => (
          <button key={k} onClick={() => quickAdd(k)}>＋{KIND_LABEL[k]}</button>
        ))}
        <span className="sep" />
        <button onClick={() => selectedId && (setPicker({ blockId: selectedId, mode: 'ref' }), setPickerQuery(''))}>
          引用文件
        </button>
        <button onClick={() => selectedId && (setPicker({ blockId: selectedId, mode: 'xref' }), setPickerQuery(''))}>
          引用标题
        </button>
        <button onClick={syncRelated}>同步相关文件</button>
        <button onClick={insertRefTable}>生成引用表</button>
        <span className="sep" />
        <span className="tpl-note">模板：荃鼎母版原样（仅表格美化，不改任何设置）</span>
        <span className="hint">快捷键：Ctrl+1~4 标题 · Ctrl+0 正文 · 标题里 Tab 降级 / Shift+Tab 升级 · 输入《 弹出引用库</span>
      </div>

      <main className="layout">
          <aside className="outline">
            <h3>大纲（自动编号）</h3>
            {headings.map((h) => (
              <div key={h.id}
                className={`ol-item lv${headingLevel(h.kind)} ${selectedId === h.id ? 'sel' : ''}`}
                onClick={() => {
                  setSelectedId(h.id);
                  blockEls.current.get(h.id)?.scrollIntoView({ block: 'center', behavior: 'smooth' });
                  blockEls.current.get(h.id)?.focus();
                }}>
                <span className="ol-num">{numbers.get(h.id)}</span>
                <span className="ol-text">{h.text || '（未命名标题）'}</span>
                <span className="ol-ops" onClick={(e) => e.stopPropagation()}>
                  <button title="在此标题下加子标题" onClick={() => {
                    const lvl = Math.min(4, headingLevel(h.kind) + 1);
                    insertAfter(h.id, b(`h${lvl}` as BlockKind, ''));
                  }}>＋</button>
                  <button title="升级" onClick={() => promote(h, -1)}>←</button>
                  <button title="降级" onClick={() => promote(h, 1)}>→</button>
                </span>
              </div>
            ))}
            {!headings.length && <p className="empty">还没有标题，点上方「＋一级标题」开始</p>}
            <div className="ol-foot">
              正文引用文件 {citations.length} 个
              {citations.length > 0 && <div className="cite-list">{citations.map((c) => `《${c}》`).join(' ')}</div>}
            </div>
          </aside>

          <section className="editor paper-editor">
            <div className="paper-stack" style={{ zoom }}>
              {/* 第一页：封面（直接在纸面上改） */}
              <div className="paper cover" style={paperStyle}>
                <img src="./logo.png" alt="" className="cover-logo" />
                <input className="cover-title cover-input" value={doc.meta.title}
                  placeholder="文件名称" onChange={(e) => setMeta({ title: e.target.value })} />
                <input className="cover-docno cover-input" value={doc.meta.docNo}
                  placeholder="文件编号" onChange={(e) => setMeta({ docNo: e.target.value })} />
                <table className="cover-meta"><tbody>
                  <tr><td>版　本</td><td><input value={doc.meta.version}
                    onChange={(e) => setMeta({ version: e.target.value })} /></td></tr>
                  <tr><td>归口部门</td><td><input value={doc.meta.department}
                    onChange={(e) => setMeta({ department: e.target.value })} /></td></tr>
                  <tr><td>生效日期</td><td><input value={doc.meta.effectiveDate}
                    onChange={(e) => setMeta({ effectiveDate: e.target.value })} /></td></tr>
                </tbody></table>
                <div className="cover-sign">
                  <div>制　定：<input value={doc.meta.author} placeholder="姓名"
                    onChange={(e) => setMeta({ author: e.target.value })} /></div>
                  <div>审　核：<input value={doc.meta.reviewer} placeholder="姓名"
                    onChange={(e) => setMeta({ reviewer: e.target.value })} /></div>
                  <div>批　准：<input value={doc.meta.approver} placeholder="姓名"
                    onChange={(e) => setMeta({ approver: e.target.value })} /></div>
                </div>
                <div className="cover-footer">{doc.meta.company}<br />{doc.meta.companyEn}</div>
              </div>

              {/* 修订记录页（所见即所得，与导出一致；删光所有行则不生成此页） */}
              {doc.meta.revisions.length > 0 && (
                <div className="paper rev-paper" style={paperStyle}>
                  <div className="toc-title">修订记录</div>
                  <table className="rev-table"><thead><tr>
                    <th style={{ width: '14%' }}>版本</th><th style={{ width: '20%' }}>日期</th>
                    <th style={{ width: '46%' }}>修订内容</th><th style={{ width: '20%' }}>修订人</th>
                  </tr></thead><tbody>
                    {doc.meta.revisions.map((r, i) => (
                      <tr key={i}>
                        {(['version', 'date', 'content', 'author'] as const).map((k) => (
                          <td key={k}><input value={r[k]} placeholder={k === 'date' ? 'YYYY-MM-DD' : ''}
                            onChange={(e) => {
                              const next = doc.meta.revisions.map((x, j) =>
                                j === i ? { ...x, [k]: e.target.value } : x);
                              setMeta({ revisions: next });
                            }} /></td>
                        ))}
                      </tr>
                    ))}
                  </tbody></table>
                  <div className="rev-tools">
                    <button onClick={() => setMeta({
                      revisions: [...doc.meta.revisions,
                        { version: doc.meta.version, date: doc.meta.effectiveDate, content: '', author: doc.meta.author }],
                    })}>＋一行</button>
                    <button onClick={() => setMeta({
                      revisions: doc.meta.revisions.slice(0, -1),
                    })}>－最后一行</button>
                    <span>删光所有行，导出时不生成修订记录页</span>
                  </div>
                </div>
              )}

              {/* 目录（自动生成，页码为正文页码） */}
              {chunk(headings, 40).map((group, gi) => (
                <div className="paper toc-paper" key={`toc${gi}`} style={paperStyle}>
                  {gi === 0 && <div className="toc-title">目录</div>}
                  {group.map((h) => (
                    <div key={h.id} className={`toc-item lv${headingLevel(h.kind)}`}
                      onClick={() => {
                        setSelectedId(h.id);
                        blockEls.current.get(h.id)?.scrollIntoView({ block: 'center', behavior: 'smooth' });
                      }}>
                      <span className="toc-num">{numbers.get(h.id)}</span>
                      <span>{h.text || '（未命名标题）'}</span>
                      <span className="toc-dots" />
                      <span>{headingPage.get(h.id) ?? 1}</span>
                    </div>
                  ))}
                  <div className="cover-footer toc-footer">{doc.meta.company}<br />{doc.meta.companyEn}</div>
                </div>
              ))}

              {/* 正文页：页眉页脚、字体字号与导出一致，直接在纸面上编辑 */}
              {(pages.length ? pages : [doc.blocks.map((x) => ({ id: x.id } as { id: string; rowStart?: number; rowEnd?: number }))]).map((items, pi) => (
                <div className="paper body-paper" key={`page${pi}`} style={paperStyle}>
                  <div className="page-header" style={{ marginTop: cm(settings.headerDist) - cm(settings.marginTop) }}>
                    <img src="./logo.png" alt="" />
                    <div className="ph-title" style={{ fontSize: `${settings.headerSize}pt` }}>{doc.meta.title}</div>
                    <table className="ph-meta"><tbody>
                      <tr><td>文件编号</td><td>{doc.meta.docNo}</td></tr>
                      <tr><td>版　本</td><td>{doc.meta.version}</td></tr>
                      <tr><td>制定部门</td><td>{doc.meta.department}</td></tr>
                    </tbody></table>
                  </div>
                  <div className="page-body">
                    {items.map((item) => {
                      const blk = doc.blocks.find((x) => x.id === item.id);
                      if (!blk) return null;
                      return (
                        <div key={`${blk.id}-${item.rowStart ?? 0}`}
                          ref={(el) => { if (el && !item.rowStart) blockWrapEls.current.set(blk.id, el); }}
                          className={`pblk ${blk.kind} ${selectedId === blk.id ? 'sel' : ''}`}
                          onClick={() => setSelectedId(blk.id)}>
                          <div className="blk-bar">
                            <select value={blk.kind}
                              onChange={(e) => setKind(blk.id, e.target.value as BlockKind)}>
                              {(Object.keys(KIND_LABEL) as BlockKind[]).map((k) =>
                                <option key={k} value={k}>{KIND_LABEL[k]}</option>)}
                            </select>
                            <span className="blk-ops">
                              <button title="引用文件"
                                onClick={() => { setPicker({ blockId: blk.id, mode: 'ref' }); setPickerQuery(''); }}>《引用</button>
                              <button title="引用本文件标题"
                                onClick={() => { setPicker({ blockId: blk.id, mode: 'xref' }); setPickerQuery(''); }}>见标题</button>
                              <button title="上移" onClick={() => moveBlock(blk.id, -1)}>↑</button>
                              <button title="下移" onClick={() => moveBlock(blk.id, 1)}>↓</button>
                              <button title="在下方加正文" onClick={() => insertAfter(blk.id, b('p', ''))}>＋段</button>
                              <button title="删除" className="danger" onClick={() => removeBlock(blk.id)}>删</button>
                            </span>
                          </div>
                          {blk.kind === 'table' ? (
                            <TableEditor blk={blk} num={numbers.get(blk.id) ?? ''}
                              onChange={(patch) => patchBlock(blk.id, patch)} />
                          ) : blk.kind === 'sheet' ? (
                            <SheetEditor blk={blk} num={numbers.get(blk.id) ?? ''}
                              rowStart={item.rowStart ?? 0} rowEnd={item.rowEnd}
                              onChange={(patch) => patchBlock(blk.id, patch)}
                              onExport={() => exportXlsx(blk)} />
                          ) : blk.kind === 'flow' ? (
                            <FlowEditor blk={blk} num={numbers.get(blk.id) ?? ''}
                              maxH={1123 - cm(settings.marginTop) - cm(settings.marginBottom) - 122}
                              onChange={(patch) => patchBlock(blk.id, patch)} />
                          ) : (
                            <div className={`pline ${blk.kind}`}>
                              {isHeading(blk.kind) &&
                                <span className="pnum">{numbers.get(blk.id)}</span>}
                              {blk.kind === 'list' && (
                                <span className="plist-nums">
                                  {blk.text.split('\n').map((_, i) => (
                                    <span key={i}>{listPrefix(blk.listStyle, blk.ordered, i)}</span>
                                  ))}
                                </span>
                              )}
                              <AutoTextarea
                                value={blk.text}
                                placeholder={
                                  isHeading(blk.kind) ? '输入标题（编号自动生成）'
                                    : blk.kind === 'list' ? '每行一条'
                                      : blk.kind === 'note' ? '注：……'
                                        : '输入正文，输入《可快速引用文件'}
                                className={`blk-text ${blk.kind}`}
                                register={(el) => { if (el) blockEls.current.set(blk.id, el); }}
                                onChange={(v) => onBlockChange(blk, v)}
                                onKeyDown={(e) => onBlockKey(e, blk)}
                                onFocus={() => setSelectedId(blk.id)}
                              />
                            </div>
                          )}
                          {blk.kind === 'list' && (
                            <label className="list-opt">项目符号
                              <select value={blk.listStyle ?? (blk.ordered ? 'paren' : 'bullet')}
                                onChange={(e) => patchBlock(blk.id, { listStyle: e.target.value })}>
                                {LIST_STYLES.map(([v, label]) =>
                                  <option key={v} value={v}>{label}</option>)}
                              </select>
                              <span className="flow-hint">每个项目占一行，回车换下一项，编号自动续</span>
                            </label>
                          )}
                        </div>
                      );
                    })}
                  </div>
                  <div className="page-footer" style={{ fontSize: `${settings.footerSize}pt`, bottom: cm(settings.footerDist) }}>{pi + 1} / {pages.length || 1}</div>
                </div>
              ))}
              <button className="add-end" onClick={() => insertAfter(null, b('h1', ''))}>
                ＋ 在文末加一级标题
              </button>
            </div>
          </section>

          <aside className="right">
            <div className="tabs">
              <button className={rightTab === 'meta' ? 'on' : ''} onClick={() => setRightTab('meta')}>文件信息</button>
              <button className={rightTab === 'refs' ? 'on' : ''} onClick={() => setRightTab('refs')}>
                引用文件库（{refs.length}）
              </button>
              <button className={rightTab === 'rules' ? 'on' : ''} onClick={() => { setRightTab('rules'); if (!report) runCheck(); }}>
                规则体检{report ? `（${report.errors + report.warns}）` : ''}
              </button>
              <button className={rightTab === 'clauses' ? 'on' : ''} onClick={() => setRightTab('clauses')}>条款库</button>
              <button className={rightTab === 'page' ? 'on' : ''} onClick={() => setRightTab('page')}>页面</button>
            </div>
            {rightTab === 'rules' ? (
              <RulesPanel report={report} busy={checking} onCheck={runCheck} onFix={applyFix} onLocate={locateIssue} />
            ) : rightTab === 'clauses' ? (
              <ClausesPanel onInsert={insertClause} />
            ) : rightTab === 'page' ? (
              <div className="meta-form">
                <p className="meta-note">页边距、页眉页脚距离与大小，屏幕纸面和导出 Word 同步生效。母版默认：边距 2cm、页眉页脚距边 1.5cm。</p>
                {([
                  ['marginTop', '上边距 (cm)'], ['marginBottom', '下边距 (cm)'],
                  ['marginLeft', '左边距 (cm)'], ['marginRight', '右边距 (cm)'],
                  ['headerDist', '页眉距纸边 (cm)'], ['footerDist', '页脚距纸边 (cm)'],
                  ['headerSize', '页眉标题字号 (pt)'], ['footerSize', '页脚页码字号 (pt)'],
                ] as [keyof PageSettings, string][]).map(([key, label]) => (
                  <label key={key}>{label}
                    <input type="number" step="0.1" min="0" value={settings[key]}
                      onChange={(e) => setSettings({ [key]: Number(e.target.value) || 0 } as Partial<PageSettings>)} />
                  </label>
                ))}
                <button onClick={() => setSettings(defaultSettings())}>恢复母版默认</button>
              </div>
            ) : rightTab === 'meta' ? (
              <div className="meta-form">
                <p className="meta-note">所见即所得：封面纸面上改的、这里填的，导出 Word 全部一致——名称、编号、版本、部门、日期、制定/审核/批准姓名、公司中英文名、修订记录页都会进导出文件，页眉页脚与文档属性自动同步。</p>
                {([
                  ['docNo', '文件编号'], ['title', '文件名称'], ['docType', '文件类型'],
                  ['version', '版本'], ['department', '归口/制定部门'], ['effectiveDate', '生效日期'],
                  ['author', '编制'], ['reviewer', '审核'], ['approver', '批准'],
                  ['company', '公司全称'], ['companyEn', '公司英文名'],
                ] as [keyof Meta, string][]).map(([key, label]) => (
                  <label key={key}>{label}
                    <input value={String(doc.meta[key])}
                      onChange={(e) => setMeta({ [key]: e.target.value } as Partial<Meta>)} />
                  </label>
                ))}
                <p className="meta-note">封面签名图与页眉页脚版式按母版保留；姓名以印刷体显示在签名图后。修订记录在封面后一页直接编辑。</p>
              </div>
            ) : (
              <div className="refs">
                <input className="ref-search" placeholder="搜索编号或名称，点击条目插入到当前块"
                  value={refQuery} onChange={(e) => setRefQuery(e.target.value)} />
                <div className="ref-list">
                  {refs
                    .filter((r) => !refQuery || r.name.includes(refQuery)
                      || r.code.toLowerCase().includes(refQuery.toLowerCase()))
                    .map((r) => (
                      <div key={r.id} className="ref-item"
                        onClick={() => {
                          if (!selectedId) { say('先在中间选中一个块，再点引用条目插入'); return; }
                          insertRef(selectedId, r);
                        }}>
                        <div><strong>《{r.name}》</strong></div>
                        <div className="ref-sub">{r.code || '（编号未填）'} · {r.type}</div>
                        <button className="danger ref-del" onClick={(e) => {
                          e.stopPropagation(); setRefs(refs.filter((x) => x.id !== r.id));
                        }}>删</button>
                      </div>
                    ))}
                </div>
                <h4>新增引用文件</h4>
                <div className="ref-add">
                  <input placeholder="编号，如 QD-QP-02" value={newRef.code}
                    onChange={(e) => setNewRef({ ...newRef, code: e.target.value })} />
                  <input placeholder="名称（不带书名号）" value={newRef.name}
                    onChange={(e) => setNewRef({ ...newRef, name: e.target.value })} />
                  <select value={newRef.type} onChange={(e) => setNewRef({ ...newRef, type: e.target.value })}>
                    {['程序文件', '作业指导书', '记录表单', '法规标准'].map((t) =>
                      <option key={t}>{t}</option>)}
                  </select>
                  <button className="primary" onClick={() => {
                    if (!newRef.name.trim()) { say('先填文件名称'); return; }
                    if (refs.some((r) => r.name === newRef.name.trim()
                      || (newRef.code && r.code === newRef.code))) {
                      say('引用库里已有这个文件，一个条目只能有一个引用文件'); return;
                    }
                    setRefs([...refs, { id: uid(), ...newRef, name: newRef.name.trim() }]);
                    setNewRef({ code: '', name: '', type: newRef.type });
                  }}>加入引用库</button>
                </div>
              </div>
            )}
          </aside>
      </main>
      </>}
      {module === 'flow' && (
        <main className="module-view">
          <div className="module-bar">
            <strong>流程图模块</strong><span>独立绘制，整图一页；也可插入 Word 文档交叉使用</span>
            <button onClick={() => {
              insertAfter(selectedId, { ...flowBlk, id: uid() });
              setModule('word'); say('流程图已插入 Word 文档');
            }}>插入到 Word 文档</button>
            <button className="primary" onClick={async () => {
              if (!validateMeta()) { setModule('word'); return; }
              if (!inTauri()) { say('导出请用桌面版'); return; }
              try {
                const model = { ...doc, blocks: [b('h1', flowBlk.caption || '流程图'), flowBlk] };
                const path = await invoke<string | null>('export_docx', { model, style });
                if (path) say(`流程图 Word 已生成：${path}`);
              } catch (e) { say(`生成失败：${e}`); }
            }}>单独导出 Word</button>
          </div>
          <div className="module-paper">
            <FlowEditor blk={flowBlk} num="图 1" maxH={980}
              onChange={(patch) => setFlowBlk((f) => ({ ...f, ...patch }))} />
          </div>
        </main>
      )}
      {module === 'excel' && (
        <main className="module-view">
          <div className="module-bar">
            <strong>Excel 模块</strong><span>独立表格与公式；也可插入 Word 文档交叉使用</span>
            <button onClick={async () => {
              if (!inTauri()) { say('导入请用桌面版'); return; }
              const blk = await invoke<Block | null>('import_xlsx');
              if (blk) { setSheetBlk({ ...blk, id: uid() }); say('Excel 已导入到模块'); }
            }}>导入 Excel</button>
            <button onClick={() => {
              insertAfter(selectedId, { ...sheetBlk, id: uid() });
              setModule('word'); say('Excel 表已插入 Word 文档');
            }}>插入到 Word 文档</button>
            <button className="primary" onClick={() => exportXlsx(sheetBlk)}>导出 Excel</button>
          </div>
          <div className="module-paper">
            <SheetEditor blk={sheetBlk} num="表 1"
              onChange={(patch) => setSheetBlk((f) => ({ ...f, ...patch }))}
              onExport={() => exportXlsx(sheetBlk)} />
          </div>
        </main>
      )}

      {picker && (
        <div className="picker-mask" onClick={() => setPicker(null)}>
          <div className="picker" onClick={(e) => e.stopPropagation()}>
            <input autoFocus placeholder={picker.mode === 'ref' ? '搜索文件编号或名称…' : '搜索本文件标题…'}
              value={pickerQuery} onChange={(e) => setPickerQuery(e.target.value)} />
            <div className="picker-list">
              {picker.mode === 'ref'
                ? pickerRefs.map((r) => (
                  <button key={r.id} onClick={() => { insertRef(picker.blockId, r); setPicker(null); }}>
                    《{r.name}》{r.code && <span>（{r.code}）</span>}
                    <em>{r.type}</em>
                  </button>
                ))
                : pickerHeadings.map((h) => (
                  <button key={h.id} onClick={() => {
                    insertText(picker.blockId, `见 ${numbers.get(h.id)}「${h.text}」`);
                    setPicker(null);
                  }}>
                    {numbers.get(h.id)}　{h.text}
                  </button>
                ))}
              {picker.mode === 'ref' && !pickerRefs.length &&
                <p className="empty">引用库里没有匹配的，去右侧「引用文件库」添加</p>}
            </div>
          </div>
        </div>
      )}
      {showLib && (
        <LibraryModal
          docTitle={doc.meta.title}
          onClose={() => setShowLib(false)}
          onSaveCurrent={saveToLibrary}
          onOpenContent={openFromLibrary}
        />
      )}
      {toast && <div className="toast">{toast}</div>}
      <footer className="statusbar">
        {doc.meta.docNo}《{doc.meta.title || '未命名'}》v{doc.meta.version} · {headings.length} 个标题 · {doc.blocks.length} 个块 · {savedAt ? `草稿已自动保存到文件 ${savedAt}` : '内容自动保存在本机'} · 可撤销 {pastRef.current.length} 步
      </footer>
    </div>
  );
}

function AutoTextarea(props: {
  value: string; placeholder: string; className: string;
  register: (el: HTMLTextAreaElement | null) => void;
  onChange: (v: string) => void;
  onKeyDown: (e: React.KeyboardEvent) => void;
  onFocus: () => void;
}) {
  const ref = useRef<HTMLTextAreaElement | null>(null);
  useEffect(() => {
    const el = ref.current;
    if (el) { el.style.height = 'auto'; el.style.height = `${el.scrollHeight}px`; }
  }, [props.value]);
  return (
    <textarea ref={(el) => { ref.current = el; props.register(el); }}
      className={props.className} value={props.value} placeholder={props.placeholder}
      rows={1} onChange={(e) => props.onChange(e.target.value)}
      onKeyDown={props.onKeyDown} onFocus={props.onFocus} />
  );
}

const FLOW_SHAPES: [FlowShape, string][] = [
  ['start', '开始'], ['process', '工序'], ['decision', '判断'], ['document', '文档'], ['end', '结束'],
];

/** 流程图绘制：节点大小/位置自由调整、判断可关联到任意工序，整图缩放进一页不截断 */
function FlowEditor({ blk, num, maxH, onChange }: {
  blk: Block; num: string; maxH: number; onChange: (patch: Partial<Block>) => void;
}) {
  const nodes = blk.flow ?? [];
  const [sel, setSel] = useState<string | null>(null);
  const [multi, setMulti] = useState<string[]>([]);
  const [snap, setSnap] = useState(true);
  const W = 642, CX = 250;
  // 默认所有方框等长：以最宽文字为准自动定宽（手动改过宽高的除外）
  const textW = (n: FlowNode) => Math.max(...n.text.split('\n').map((l) =>
    [...l].reduce((a, c) => a + (c.charCodeAt(0) > 255 ? 16 : 9), 0)), 0)
    + (n.shape === 'decision' ? 110 : 56);
  const autoW = Math.min(380, Math.max(200, ...nodes.map(textW)));
  const nodeW = (n: FlowNode) => n.w ?? autoW;
  const nodeH = (n: FlowNode) => n.h ?? Math.max(n.shape === 'decision' ? 64 : 46,
    30 + n.text.split('\n').length * 18);
  const nodeCX = (n: FlowNode) => CX + (n.xOff ?? 0);
  const GAP = 30;
  const totalH = nodes.reduce((a, n) => a + nodeH(n) + GAP, 0) - GAP + 8;
  const scale = Math.min(1, Math.max(0.35, (maxH - 40) / totalH));
  let y = 4;
  const placed = nodes.map((n) => { const top = y + (n.yOff ?? 0); y += nodeH(n) + GAP; return { n, top, h: nodeH(n), w: nodeW(n), cx: nodeCX(n) }; });
  const patchNode = (id: string, patch: Partial<FlowNode>) =>
    onChange({ flow: nodes.map((n) => (n.id === id ? { ...n, ...patch } : n)) });
  const selNode = nodes.find((n) => n.id === sel);
  const shapeEl = (n: FlowNode, top: number, h: number, w: number, cx: number) => {
    const x = cx - w / 2;
    const common = { fill: n.shape === 'decision' ? '#fff7e6' : '#eef4fb', stroke: sel === n.id || multi.includes(n.id) ? '#b3261e' : '#0b5fa5', strokeWidth: sel === n.id || multi.includes(n.id) ? 2.2 : 1.6 };
    switch (n.shape) {
      case 'start': case 'end':
        return <rect x={x} y={top} width={w} height={h} rx={h / 2} {...common} />;
      case 'decision':
        return <polygon points={`${cx},${top} ${cx + w / 2},${top + h / 2} ${cx},${top + h} ${cx - w / 2},${top + h / 2}`} {...common} />;
      case 'document':
        return <path d={`M${x},${top} H${x + w} V${top + h - 10} Q${cx},${top + h + 8} ${x},${top + h - 10} Z`} {...common} />;
      default:
        return <rect x={x} y={top} width={w} height={h} rx={4} {...common} />;
    }
  };
  const dragSize = (n: FlowNode) => (e: React.MouseEvent) => {
    e.preventDefault(); e.stopPropagation();
    const startX = e.clientX, startY = e.clientY;
    const startW = nodeW(n), startH = nodeH(n);
    const sn = (v: number) => (snap ? Math.round(v / 10) * 10 : Math.round(v));
    const move = (ev: MouseEvent) => patchNode(n.id, {
      w: Math.max(90, Math.min(420, sn(startW + (ev.clientX - startX) * 2 / scale))),
      h: Math.max(30, Math.min(140, sn(startH + (ev.clientY - startY) / scale))),
    });
    const up = () => { window.removeEventListener('mousemove', move); window.removeEventListener('mouseup', up); };
    window.addEventListener('mousemove', move); window.addEventListener('mouseup', up);
  };
  const dragMove = (n: FlowNode) => (e: React.MouseEvent) => {
    if ((e.target as HTMLElement).tagName === 'TEXTAREA') return;
    e.preventDefault();
    const startX = e.clientX; const startOff = n.xOff ?? 0;
    const move = (ev: MouseEvent) => patchNode(n.id, {
      xOff: Math.max(-170, Math.min(170,
        snap ? Math.round((startOff + (ev.clientX - startX) / scale) / 10) * 10
          : Math.round(startOff + (ev.clientX - startX) / scale))),
    });
    const up = () => { window.removeEventListener('mousemove', move); window.removeEventListener('mouseup', up); };
    window.addEventListener('mousemove', move); window.addEventListener('mouseup', up);
  };
  const targets = () => (multi.length >= 2 ? nodes.filter((n) => multi.includes(n.id)) : nodes);
  const align = (mode: 'left' | 'center' | 'right') => {
    const list = multi.length >= 2 ? targets() : selNode ? [selNode] : [];
    if (!list.length) return;
    const ref = Math.max(...list.map(nodeW));
    onChange({ flow: nodes.map((n) => {
      if (!list.some((x) => x.id === n.id)) return n;
      const w = nodeW(n);
      const xOff = mode === 'center' ? 0 : mode === 'left' ? -(ref - w) / 2 : (ref - w) / 2;
      return { ...n, xOff: Math.round(xOff) };
    }) });
  };
  const distribute = () => {
    // 平均分布：选中（或全部）节点纵向间距拉平、横向居中
    const list = targets();
    onChange({ flow: nodes.map((n) =>
      list.some((x) => x.id === n.id) ? { ...n, yOff: 0, xOff: 0 } : n) });
  };
  const oneClick = () => {
    // 一键对齐：全部等宽（按最宽文字）+ 居中 + 均匀间距
    onChange({ flow: nodes.map((n) => ({ ...n, w: undefined, h: undefined, xOff: 0, yOff: 0 })) });
    setMulti([]);
  };
  return (
    <div className="flow-editor">
      <div className="caption-row paper-caption flow-caption">
        <span>{num}</span>
        <input placeholder="图题，如：生产工艺流程图" value={blk.caption ?? ''}
          onChange={(e) => onChange({ caption: e.target.value })} />
      </div>
      {selNode && (
        <div className="flow-tools">
          <select value={selNode.shape}
            onChange={(e) => patchNode(selNode.id, { shape: e.target.value as FlowShape })}>
            {FLOW_SHAPES.map(([v, label]) => <option key={v} value={v}>{label}</option>)}
          </select>
          <button onClick={() => {
            const i = nodes.findIndex((n) => n.id === selNode.id);
            const next = [...nodes];
            next.splice(i + 1, 0, { id: uid(), shape: 'process', text: '新工序' });
            onChange({ flow: next });
          }}>＋节点</button>
          <button onClick={() => {
            const i = nodes.findIndex((n) => n.id === selNode.id);
            if (i > 0) { const next = [...nodes]; [next[i - 1], next[i]] = [next[i], next[i - 1]]; onChange({ flow: next }); }
          }}>↑</button>
          <button onClick={() => {
            const i = nodes.findIndex((n) => n.id === selNode.id);
            if (i < nodes.length - 1) { const next = [...nodes]; [next[i + 1], next[i]] = [next[i], next[i + 1]]; onChange({ flow: next }); }
          }}>↓</button>
          <button className="danger" onClick={() => onChange({ flow: nodes.filter((n) => n.id !== selNode.id) })}>删节点</button>
          <span className="flow-sep" />
          <label>宽<input type="number" value={nodeW(selNode)}
            onChange={(e) => patchNode(selNode.id, { w: Number(e.target.value) || 240 })} /></label>
          <label>高<input type="number" value={nodeH(selNode)}
            onChange={(e) => patchNode(selNode.id, { h: Number(e.target.value) || 46 })} /></label>
          <button title="左对齐" onClick={() => align('left')}>左齐</button>
          <button title="居中对齐" onClick={() => align('center')}>居中</button>
          <button title="右对齐" onClick={() => align('right')}>右齐</button>
          <button title="全部节点居中" onClick={() =>
            onChange({ flow: nodes.map((n) => ({ ...n, xOff: 0 })) })}>全居中</button>
          <button title="选中节点平均分布（未多选则全部）" onClick={distribute}>平均分布</button>
          <button title="全部等宽居中均匀间距" onClick={oneClick}>一键对齐</button>
          <label title="拖动时按 10px 网格吸附">
            <input type="checkbox" checked={snap} onChange={(e) => setSnap(e.target.checked)} />网格吸附
          </label>
          <span className="flow-hint">Shift+点选多选{multi.length ? `（已选 ${multi.length}）` : ''}，对齐作用于多选</span>
          {selNode.shape === 'decision' && (
            <label>否→
              <select value={selNode.branchTarget ?? ''}
                onChange={(e) => patchNode(selNode.id, { branchTarget: e.target.value || undefined })}>
                <option value="">分支框</option>
                {nodes.filter((n) => n.id !== selNode.id).map((n, i) => (
                  <option key={n.id} value={n.id}>关联到：{n.text || `节点${i + 1}`}</option>
                ))}
              </select>
            </label>
          )}
        </div>
      )}
      <svg width={W} height={totalH * scale} viewBox={`0 0 ${W} ${totalH}`} className="flow-svg">
        <defs>
          <pattern id={`grid-${blk.id}`} width="10" height="10" patternUnits="userSpaceOnUse">
            <path d="M10,0 L0,0 0,10" fill="none" stroke="#e3ebf4" strokeWidth="0.6" />
          </pattern>
          <marker id={`arr-${blk.id}`} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
            <path d="M0,0 L10,5 L0,10 z" fill="#0b5fa5" />
          </marker>
          <marker id={`arrR-${blk.id}`} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
            <path d="M0,0 L10,5 L0,10 z" fill="#b3261e" />
          </marker>
        </defs>
        {snap && <rect x={0} y={0} width={W} height={totalH} fill={`url(#grid-${blk.id})`} />}
        {placed.map(({ n, top, h, w, cx }, i) => {
          const target = n.shape === 'decision' && n.branchTarget
            ? placed.find((p) => p.n.id === n.branchTarget) : undefined;
          const laneX = 560;
          return (
            <g key={n.id} onClick={(e) => {
              setSel(n.id);
              if (e.shiftKey) setMulti((m) => m.includes(n.id) ? m.filter((x) => x !== n.id) : [...m, n.id]);
              else setMulti([]);
            }} onMouseDown={dragMove(n)}>
              {i > 0 && (
                <path d={`M${placed[i - 1].cx},${top - GAP} L${placed[i - 1].cx},${top - GAP / 2} L${cx},${top - GAP / 2} L${cx},${top - 2}`}
                  fill="none" stroke="#0b5fa5" strokeWidth={1.6} markerEnd={`url(#arr-${blk.id})`} />
              )}
              {placed[i - 1]?.n.shape === 'decision' && (
                <text x={cx + 8} y={top - GAP / 2 + 4} fontSize={12} fill="#0b5fa5">是</text>
              )}
              {shapeEl(n, top, h, w, cx)}
              <foreignObject x={cx - w / 2 + 16} y={top} width={w - 32} height={h}>
                <div className="flow-text-wrap">
                  <textarea className="flow-text" value={n.text} rows={2}
                    onChange={(e) => patchNode(n.id, { text: e.target.value })}
                    onFocus={() => setSel(n.id)} />
                </div>
              </foreignObject>
              {sel === n.id && (
                <circle cx={cx + w / 2} cy={top + h} r={7} fill="#b3261e" stroke="#fff" strokeWidth={2}
                  style={{ cursor: 'nwse-resize' }} onMouseDown={dragSize(n)}>
                  <title>拖动调整方框大小</title>
                </circle>
              )}
              {n.shape === 'decision' && !target && (
                <g>
                  <line x1={cx + w / 2} y1={top + h / 2} x2={cx + w / 2 + 62} y2={top + h / 2}
                    stroke="#b3261e" strokeWidth={1.6} markerEnd={`url(#arrR-${blk.id})`} />
                  <text x={cx + w / 2 + 22} y={top + h / 2 - 6} fontSize={12} fill="#b3261e">否</text>
                  <rect x={cx + w / 2 + 64} y={top + h / 2 - 23} width={150} height={46} rx={4}
                    fill="#fdf0ef" stroke="#b3261e" strokeWidth={1.4} />
                  <foreignObject x={cx + w / 2 + 72} y={top + h / 2 - 23} width={134} height={46}>
                    <div className="flow-text-wrap">
                      <textarea className="flow-text" value={n.branch ?? ''} rows={2} placeholder="分支处理"
                        onChange={(e) => patchNode(n.id, { branch: e.target.value })}
                        onFocus={() => setSel(n.id)} />
                    </div>
                  </foreignObject>
                </g>
              )}
              {n.shape === 'decision' && target && (
                <g>
                  <path d={`M${cx + w / 2},${top + h / 2} L${laneX},${top + h / 2} L${laneX},${target.top + target.h / 2} L${target.cx + target.w / 2 + 2},${target.top + target.h / 2}`}
                    fill="none" stroke="#b3261e" strokeWidth={1.6} markerEnd={`url(#arrR-${blk.id})`} />
                  <text x={cx + w / 2 + 22} y={top + h / 2 - 6} fontSize={12} fill="#b3261e">否</text>
                </g>
              )}
            </g>
          );
        })}
      </svg>
    </div>
  );
}

/** Excel 模块：网格预览、公式计算、列宽行高调整、导出 xlsx */
function SheetEditor({ blk, num, rowStart = 0, rowEnd, onChange, onExport }: {
  blk: Block; num: string; rowStart?: number; rowEnd?: number;
  onChange: (patch: Partial<Block>) => void; onExport: () => void;
}) {
  const allRows = blk.rows ?? [['']];
  const rows = allRows;
  const cols = Math.max(...rows.map((r) => r.length), 1);
  const widths = blk.colWidths && blk.colWidths.length === cols
    ? blk.colWidths : Array(cols).fill(1 / cols);
  const [focus, setFocus] = useState<string | null>(null);
  const setCell = (r: number, c: number, v: string) => {
    const next = rows.map((row) => [...row]);
    while (next[r].length < cols) next[r].push('');
    next[r][c] = v;
    onChange({ rows: next });
  };
  const dragCol = (c: number) => (e: React.MouseEvent) => {
    e.preventDefault();
    const startX = e.clientX; const start = [...widths];
    const tableW = (e.currentTarget as HTMLElement).closest('table')?.clientWidth ?? 642;
    const move = (ev: MouseEvent) => {
      const delta = (ev.clientX - startX) / tableW;
      const next = [...start];
      next[c] = Math.max(0.04, start[c] + delta);
      if (c + 1 < cols) next[c + 1] = Math.max(0.04, start[c + 1] - delta);
      const sum = next.reduce((a, x) => a + x, 0);
      onChange({ colWidths: next.map((x) => x / sum) });
    };
    const up = () => { window.removeEventListener('mousemove', move); window.removeEventListener('mouseup', up); };
    window.addEventListener('mousemove', move); window.addEventListener('mouseup', up);
  };
  const dragRow = (r: number) => (e: React.MouseEvent) => {
    e.preventDefault();
    const startY = e.clientY; const start = blk.rowHeights?.[r] ?? 20;
    const move = (ev: MouseEvent) => {
      const heights = [...(blk.rowHeights ?? [])];
      heights[r] = Math.max(14, Math.round(start + (ev.clientY - startY) * 0.75));
      onChange({ rowHeights: heights });
    };
    const up = () => { window.removeEventListener('mousemove', move); window.removeEventListener('mouseup', up); };
    window.addEventListener('mousemove', move); window.addEventListener('mouseup', up);
  };
  return (
    <div className="sheet-editor">
      {rowStart === 0 && (
      <div className="caption-row paper-caption">
        <span>{num}</span>
        <input placeholder="表题" value={blk.caption ?? ''}
          onChange={(e) => onChange({ caption: e.target.value })} />
        <span className="sheet-tools">
          <input className="sheet-name" value={blk.sheetName ?? 'Sheet1'} title="工作表名"
            onChange={(e) => onChange({ sheetName: e.target.value })} />
          <button onClick={() => onChange({ rows: [...rows, Array(cols).fill('')] })}>＋行</button>
          <button onClick={() => onChange({ rows: rows.map((r) => [...r, '']), colWidths: undefined })}>＋列</button>
          <button onClick={() => rows.length > 1 && onChange({ rows: rows.slice(0, -1) })}>－行</button>
          <button onClick={() => cols > 1 && onChange({ rows: rows.map((r) => r.slice(0, -1)), colWidths: undefined })}>－列</button>
          <button className="primary" onClick={onExport}>导出 Excel</button>
        </span>
      </div>
      )}
      {rowStart === 0 && (
        <div className="sheet-format">
          <label>字体
            <select value={blk.fontFamily ?? 'MiSans'}
              onChange={(e) => onChange({ fontFamily: e.target.value })}>
              {['MiSans', 'Microsoft YaHei', 'SimSun', 'SimHei', 'FangSong', 'KaiTi'].map((f) =>
                <option key={f} value={f}>{({ MiSans: 'MiSans', 'Microsoft YaHei': '微软雅黑', SimSun: '宋体', SimHei: '黑体', FangSong: '仿宋', KaiTi: '楷体' } as Record<string, string>)[f]}</option>)}
            </select>
          </label>
          <label>字号
            <input type="number" min={8} max={28} value={blk.fontSize ?? 11}
              onChange={(e) => onChange({ fontSize: Number(e.target.value) || 11 })} />pt
          </label>
          <button onClick={() => onChange({
            rowHeights: rows.map(() => Math.round(
              rows.reduce((a, _, r) => a + (blk.rowHeights?.[r] ?? 21), 0) / Math.max(1, rows.length))),
          })}>平均行高</button>
          <button onClick={() => onChange({ colWidths: Array(cols).fill(1 / cols) })}>平均列宽</button>
          <span className="flow-hint">行数多自动分页，续页重复表头</span>
        </div>
      )}
      <table className="sheet-grid" style={{ tableLayout: 'fixed', fontFamily: blk.fontFamily ?? 'MiSans', fontSize: `${blk.fontSize ?? 11}pt` }}>
        <colgroup><col style={{ width: 34 }} />{widths.map((w, i) =>
          <col key={i} style={{ width: `calc((100% - 34px) * ${w})` }} />)}</colgroup>
        <thead>
          <tr><th className="sheet-corner" />{Array.from({ length: cols }, (_, c) => (
            <th key={c} className="sheet-colhead">{colName(c)}
              {c < cols - 1 && <span className="col-drag" onMouseDown={dragCol(c)} />}
            </th>))}</tr>
        </thead>
        <tbody>
          {rows.slice(rowStart, rowEnd).map((row, ri) => { const r = rowStart + ri; return (
            <tr key={r} style={blk.rowHeights?.[r] ? { height: `${blk.rowHeights[r]}pt` } : undefined}>
              <th className="sheet-rowhead">{r + 1}
                <span className="row-drag" onMouseDown={dragRow(r)} /></th>
              {Array.from({ length: cols }, (_, c) => {
                const key = `${r},${c}`;
                const raw = row[c] ?? '';
                return (
                  <td key={c} className={r === 0 ? 'th' : ''}>
                    <input value={focus === key ? raw : evalCell(rows, r, c)}
                      onFocus={() => setFocus(key)} onBlur={() => setFocus(null)}
                      onChange={(e) => setCell(r, c, e.target.value)} />
                  </td>
                );
              })}
            </tr>
          ); })}
        </tbody>
      </table>
      {rowStart === 0 && <div className="tbl-hint">公式如 =SUM(E2:E3)、=C2*D2；拖列头边线调列宽、行号底线调行高；导出 Word 时按计算结果成表</div>}
    </div>
  );
}

function TableEditor({ blk, num, onChange }: {
  blk: Block; num: string; onChange: (patch: Partial<Block>) => void;
}) {
  const rows = blk.rows ?? [['']];
  const cols = rows[0]?.length ?? 1;
  const widths = blk.colWidths && blk.colWidths.length === cols
    ? blk.colWidths : Array(cols).fill(1 / cols);
  const setCell = (r: number, c: number, v: string) => {
    const next = rows.map((row) => [...row]);
    next[r][c] = v;
    onChange({ rows: next });
  };
  const dragCol = (c: number) => (e: React.MouseEvent) => {
    e.preventDefault();
    const startX = e.clientX; const start = [...widths];
    const tableW = (e.currentTarget as HTMLElement).closest('table')?.clientWidth ?? 642;
    const move = (ev: MouseEvent) => {
      const delta = (ev.clientX - startX) / tableW;
      const next = [...start];
      next[c] = Math.max(0.05, start[c] + delta);
      if (c + 1 < cols) next[c + 1] = Math.max(0.05, start[c + 1] - delta);
      const sum = next.reduce((a, x) => a + x, 0);
      onChange({ colWidths: next.map((x) => x / sum) });
    };
    const up = () => { window.removeEventListener('mousemove', move); window.removeEventListener('mouseup', up); };
    window.addEventListener('mousemove', move); window.addEventListener('mouseup', up);
  };
  const dragRow = (r: number) => (e: React.MouseEvent) => {
    e.preventDefault();
    const startY = e.clientY;
    const start = blk.rowHeights?.[r] ?? 24;
    const move = (ev: MouseEvent) => {
      const heights = [...(blk.rowHeights ?? [])];
      heights[r] = Math.max(16, Math.round(start + (ev.clientY - startY) * 0.75));
      onChange({ rowHeights: heights });
    };
    const up = () => { window.removeEventListener('mousemove', move); window.removeEventListener('mouseup', up); };
    window.addEventListener('mousemove', move); window.addEventListener('mouseup', up);
  };
  return (
    <div className="table-editor">
      <div className="caption-row paper-caption">
        <span>{num}</span>
        <input placeholder="表题，如：规范性引用文件" value={blk.caption ?? ''}
          onChange={(e) => onChange({ caption: e.target.value })} />
        <label className="tbl-w">表宽
          <input type="range" min={40} max={100} value={blk.tableWidth ?? 100}
            onChange={(e) => onChange({ tableWidth: Number(e.target.value) })} />
          {blk.tableWidth ?? 100}%
        </label>
        <button onClick={() => onChange({ rows: [...rows, rows[0].map(() => '')] })}>＋行</button>
        <button onClick={() => onChange({ rows: rows.map((r) => [...r, '']), colWidths: undefined })}>＋列</button>
        <button onClick={() => rows.length > 1 && onChange({ rows: rows.slice(0, -1) })}>－行</button>
        <button onClick={() => rows[0].length > 1 && onChange({ rows: rows.map((r) => r.slice(0, -1)), colWidths: undefined })}>－列</button>
      </div>
      <table style={{ width: `${blk.tableWidth ?? 100}%`, margin: '0 auto', tableLayout: 'fixed' }}>
        <colgroup>{widths.map((w, i) => <col key={i} style={{ width: `${w * 100}%` }} />)}</colgroup>
        <tbody>
          {rows.map((row, r) => (
            <tr key={r} style={blk.rowHeights?.[r] ? { height: `${blk.rowHeights[r]}pt` } : undefined}>
              {row.map((cell, c) => (
                <td key={c} className={r === 0 ? 'th' : ''}>
                  <textarea value={cell} rows={1} onChange={(e) => setCell(r, c, e.target.value)} />
                  {c < cols - 1 && <span className="col-drag" title="拖动调列宽" onMouseDown={dragCol(c)} />}
                  {c === 0 && <span className="row-drag" title="拖动调行高" onMouseDown={dragRow(r)} />}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
      <div className="tbl-hint">拖列边线调列宽、拖行底线调行高，导出 Word 同步</div>
    </div>
  );
}

function chunk<T>(arr: T[], size: number): T[][] {
  if (!arr.length) return [[]];
  const out: T[][] = [];
  for (let i = 0; i < arr.length; i += size) out.push(arr.slice(i, i + size));
  return out;
}
