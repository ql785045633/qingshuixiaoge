import { useEffect, useMemo, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  Block, BlockKind, DocModel, Meta, RefEntry, STYLE_PRESETS, TEMPLATES,
  b, computeNumbers, defaultMeta, headingLevel, isHeading, scanCitations, seedRefs, uid,
} from './model';

const inTauri = () => '__TAURI_INTERNALS__' in window;

function load<T>(key: string, fallback: () => T): T {
  try {
    const raw = localStorage.getItem(key);
    if (raw) return JSON.parse(raw) as T;
  } catch { /* ignore */ }
  return fallback();
}

const KIND_LABEL: Record<BlockKind, string> = {
  h1: '一级标题', h2: '二级标题', h3: '三级标题', h4: '四级标题',
  p: '正文', list: '列表', table: '表格', note: '注释', appendix: '附录',
};

export default function App() {
  const [doc, setDoc] = useState<DocModel>(() => load('qd-docgen-doc', () => ({
    meta: { ...defaultMeta(), title: '文件控制程序', docNo: 'QD-QP-01' },
    styleId: 'quanding',
    blocks: TEMPLATES[0].make(),
  })));
  const [refs, setRefs] = useState<RefEntry[]>(() => load('qd-docgen-refs', seedRefs));
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [zoom, setZoom] = useState(1);
  const [pages, setPages] = useState<string[][]>([]);
  const [toast, setToast] = useState('');
  const [picker, setPicker] = useState<{ blockId: string; mode: 'ref' | 'xref' } | null>(null);
  const [pickerQuery, setPickerQuery] = useState('');
  const [showTemplates, setShowTemplates] = useState(false);
  const [rightTab, setRightTab] = useState<'meta' | 'refs'>('meta');
  const [refQuery, setRefQuery] = useState('');
  const [newRef, setNewRef] = useState({ code: '', name: '', type: '程序文件' });
  const [backend, setBackend] = useState('');
  const blockEls = useRef(new Map<string, HTMLTextAreaElement | HTMLInputElement>());
  const blockWrapEls = useRef(new Map<string, HTMLDivElement>());
  const pendingFocus = useRef<string | null>(null);

  const numbers = useMemo(() => computeNumbers(doc.blocks), [doc.blocks]);
  const headings = doc.blocks.filter((x) => isHeading(x.kind));
  const style = STYLE_PRESETS.find((s) => s.id === doc.styleId) ?? STYLE_PRESETS[0];
  const citations = useMemo(() => scanCitations(doc.blocks), [doc.blocks]);
  const headingPage = useMemo(() => {
    const map = new Map<string, number>();
    pages.forEach((ids, i) => ids.forEach((id) => map.set(id, i + 1)));
    return map;
  }, [pages]);

  useEffect(() => { localStorage.setItem('qd-docgen-doc', JSON.stringify(doc)); }, [doc]);
  useEffect(() => { localStorage.setItem('qd-docgen-refs', JSON.stringify(refs)); }, [refs]);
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

  // 所见即所得分页：按纸面实际高度把正文块分到 A4 页，目录页码随之生成
  useEffect(() => {
    const raf = requestAnimationFrame(() => {
      const CONTENT_H = 838; // A4 内容区高(px)：1123 - 上下边距152 - 页眉约92 - 页脚预留41
      const result: string[][] = [];
      let cur: string[] = []; let used = 0;
      doc.blocks.forEach((blk, i) => {
        const h = blockWrapEls.current.get(blk.id)?.offsetHeight ?? 34;
        const nextH = i + 1 < doc.blocks.length
          ? (blockWrapEls.current.get(doc.blocks[i + 1].id)?.offsetHeight ?? 34) : 0;
        const keepNext = isHeading(blk.kind) ? Math.min(nextH, 60) : 0;
        if (cur.length && (blk.kind === 'appendix' || used + h + keepNext > CONTENT_H)) {
          result.push(cur); cur = []; used = 0;
        }
        cur.push(blk.id); used += h;
      });
      if (cur.length || !result.length) result.push(cur);
      setPages((old) => (JSON.stringify(old) === JSON.stringify(result) ? old : result));
    });
    return () => cancelAnimationFrame(raf);
  }, [doc.blocks, doc.meta, zoom]);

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
      : kind === 'list' ? { ordered: false } : {};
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
    const source = matched.length ? matched : refs.filter((r) => r.code);
    if (!source.length) { say('引用库里还没有带编号的文件，先在右侧引用库添加'); return; }
    const rows = [['序号', '文件编号／文号', '文件名称'],
      ...source.map((r, i) => [String(i + 1), r.code, `《${r.name}》`])];
    insertAfter(selectedId, b('table', '', { caption: '规范性引用文件', rows }));
    say(`已插入引用文件表（${source.length} 条）`);
  };

  const newFromTemplate = (tplId: string) => {
    const tpl = TEMPLATES.find((t) => t.id === tplId)!;
    if (!window.confirm(`新建「${tpl.name}」？当前内容会保留在自动保存里被覆盖，建议先保存项目。`)) return;
    setDoc({
      meta: { ...defaultMeta(), docType: tpl.docType, docNo: tpl.docNoHint, title: '' },
      styleId: doc.styleId,
      blocks: tpl.make(),
    });
    setShowTemplates(false);
    setRightTab('meta');
    say(`已生成${tpl.name}骨架，在右侧填文件编号和名称`);
  };

  const exportDocx = async () => {
    if (!doc.meta.title.trim()) { say('先填文件名称（右侧文件信息），封面和页眉都取它'); setRightTab('meta'); return; }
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
      const parsed = JSON.parse(raw) as { doc: DocModel; refs?: RefEntry[] };
      setDoc(parsed.doc);
      if (parsed.refs?.length) setRefs(parsed.refs);
      say('项目已打开');
    } catch (e) { say(`打开失败：${e}`); }
  };
  const importDocx = async () => {
    if (!inTauri()) { say('导入 DOCX 请用桌面版（Rust 解析）'); return; }
    try {
      const imported = await invoke<DocModel | null>('import_docx');
      if (!imported) return;
      setDoc({ ...imported, styleId: doc.styleId });
      say(`已导入《${imported.meta.title}》，共 ${imported.blocks.length} 个块，检查标题层级后即可重新生成`);
    } catch (e) { say(`导入失败：${e}`); }
  };

  const onBlockKey = (e: React.KeyboardEvent, blk: Block) => {
    if (e.ctrlKey && ['1', '2', '3', '4'].includes(e.key)) {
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
          <button onClick={openProject}>打开项目</button>
          <button onClick={saveProject}>保存项目</button>
          <span className="zoom-ctl">
            <button onClick={() => setZoom((z) => Math.max(0.6, +(z - 0.1).toFixed(2)))}>－</button>
            <span>{Math.round(zoom * 100)}%</span>
            <button onClick={() => setZoom((z) => Math.min(1.4, +(z + 0.1).toFixed(2)))}>＋</button>
          </span>
          <button className="primary" onClick={exportDocx}>生成 DOCX</button>
        </div>
      </header>

      <div className="quickbar">
        <span className="qb-label">快速插入（在选中块之后）：</span>
        {(['h1', 'h2', 'h3', 'h4', 'p', 'list', 'table', 'note', 'appendix'] as BlockKind[]).map((k) => (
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
              <div className="paper cover">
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
                  <div>制　定：<input value={doc.meta.author} placeholder=""
                    onChange={(e) => setMeta({ author: e.target.value })} /></div>
                  <div>审　核：<input value={doc.meta.reviewer}
                    onChange={(e) => setMeta({ reviewer: e.target.value })} /></div>
                  <div>批　准：<input value={doc.meta.approver}
                    onChange={(e) => setMeta({ approver: e.target.value })} /></div>
                </div>
                <div className="cover-footer">{doc.meta.company}<br />{doc.meta.companyEn}</div>
              </div>

              {/* 第二页起：目录（自动生成，页码为正文页码） */}
              {chunk(headings, 40).map((group, gi) => (
                <div className="paper toc-paper" key={`toc${gi}`}>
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
              {(pages.length ? pages : [doc.blocks.map((x) => x.id)]).map((ids, pi) => (
                <div className="paper body-paper" key={`page${pi}`}>
                  <div className="page-header">
                    <img src="./logo.png" alt="" />
                    <div className="ph-title">{doc.meta.title}</div>
                    <table className="ph-meta"><tbody>
                      <tr><td>文件编号</td><td>{doc.meta.docNo}</td></tr>
                      <tr><td>版　本</td><td>{doc.meta.version}</td></tr>
                      <tr><td>制定部门</td><td>{doc.meta.department}</td></tr>
                    </tbody></table>
                  </div>
                  <div className="page-body">
                    {ids.map((id) => {
                      const blk = doc.blocks.find((x) => x.id === id);
                      if (!blk) return null;
                      return (
                        <div key={blk.id}
                          ref={(el) => { if (el) blockWrapEls.current.set(blk.id, el); }}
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
                          ) : (
                            <div className={`pline ${blk.kind}`}>
                              {isHeading(blk.kind) &&
                                <span className="pnum">{numbers.get(blk.id)}</span>}
                              {blk.kind === 'list' && (
                                <span className="plist-nums">
                                  {blk.text.split('\n').map((_, i) => (
                                    <span key={i}>{blk.ordered ? `（${i + 1}）` : '·'}</span>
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
                            <label className="list-opt">
                              <input type="checkbox" checked={!!blk.ordered}
                                onChange={(e) => patchBlock(blk.id, { ordered: e.target.checked })} />
                              数字编号（1. 2. 3.）
                            </label>
                          )}
                        </div>
                      );
                    })}
                  </div>
                  <div className="page-footer">{pi + 1} / {pages.length || 1}</div>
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
            </div>
            {rightTab === 'meta' ? (
              <div className="meta-form">
                <p className="meta-note">只填一次：封面、页眉、页脚、导出文件名和文档属性全部自动同步，不会再出现页眉标题与封面对不上的情况。</p>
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
                <p className="meta-note">封面签名图、公司名、页眉页脚按母版原样保留；这里只改文件名称、编号、版本、部门和生效日期的内容。</p>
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
                    setRefs([...refs, { id: uid(), ...newRef, name: newRef.name.trim() }]);
                    setNewRef({ code: '', name: '', type: newRef.type });
                  }}>加入引用库</button>
                </div>
              </div>
            )}
          </aside>
      </main>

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
      {toast && <div className="toast">{toast}</div>}
      <footer className="statusbar">
        {doc.meta.docNo}《{doc.meta.title || '未命名'}》v{doc.meta.version} · {headings.length} 个标题 · {doc.blocks.length} 个块 · 内容自动保存在本机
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

function TableEditor({ blk, num, onChange }: {
  blk: Block; num: string; onChange: (patch: Partial<Block>) => void;
}) {
  const rows = blk.rows ?? [['']];
  const setCell = (r: number, c: number, v: string) => {
    const next = rows.map((row) => [...row]);
    next[r][c] = v;
    onChange({ rows: next });
  };
  return (
    <div className="table-editor">
      <div className="caption-row paper-caption">
        <span>{num}</span>
        <input placeholder="表题，如：规范性引用文件" value={blk.caption ?? ''}
          onChange={(e) => onChange({ caption: e.target.value })} />
        <button onClick={() => onChange({ rows: [...rows, rows[0].map(() => '')] })}>＋行</button>
        <button onClick={() => onChange({ rows: rows.map((r) => [...r, '']) })}>＋列</button>
        <button onClick={() => rows.length > 1 && onChange({ rows: rows.slice(0, -1) })}>－行</button>
        <button onClick={() => rows[0].length > 1 && onChange({ rows: rows.map((r) => r.slice(0, -1)) })}>－列</button>
      </div>
      <table>
        <tbody>
          {rows.map((row, r) => (
            <tr key={r}>
              {row.map((cell, c) => (
                <td key={c} className={r === 0 ? 'th' : ''}>
                  <textarea value={cell} rows={1} onChange={(e) => setCell(r, c, e.target.value)} />
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function chunk<T>(arr: T[], size: number): T[][] {
  if (!arr.length) return [[]];
  const out: T[][] = [];
  for (let i = 0; i < arr.length; i += size) out.push(arr.slice(i, i + size));
  return out;
}
