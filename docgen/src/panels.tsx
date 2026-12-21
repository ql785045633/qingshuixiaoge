import { useEffect, useMemo, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { Block, DocModel } from './model';

export interface Issue {
  id: string; level: 'error' | 'warn' | 'info'; rule: string;
  msg: string; detail: string; blockId?: string; fix?: string;
}
export interface Report {
  issues: Issue[]; errors: number; warns: number; infos: number; score: number;
}

const LVL_TEXT: Record<string, string> = { error: '必改', warn: '建议改', info: '提示' };
const FIX_TEXT: Record<string, string> = {
  level: '层级跳级 → 拉平到上一级 +1',
  renumber: '编号断链 → 按章节结构顺排重编号',
  demote: '像长句的标题 → 转成正文',
  refs: '参考文件章 → 补齐正文引用',
  forms: '使用表单 → 按标准编号/名称归一',
  space: '编号 → 去掉多余空格',
};

const inTauri = () => '__TAURI_INTERNALS__' in window;

/** 规则体检面板 */
export function RulesPanel(props: {
  report: Report | null; busy: boolean;
  onCheck: () => void; onFix: (fix?: string) => void; onLocate: (blockId: string) => void;
}) {
  const { report, busy, onCheck, onFix, onLocate } = props;
  const fixable = useMemo(() => {
    if (!report) return [] as string[];
    const s = new Set<string>();
    report.issues.forEach((i) => { if (i.fix) s.add(i.fix); });
    return [...s];
  }, [report]);
  return (
    <div className="rules-panel">
      <div className="rule-head">
        <div className={`score ${report ? (report.score >= 90 ? 'good' : report.score >= 70 ? 'mid' : 'bad') : ''}`}>
          {report ? report.score : '—'}<span>分</span>
        </div>
        <div className="rule-counts">
          <span className="c-error">必改 {report?.errors ?? 0}</span>
          <span className="c-warn">建议 {report?.warns ?? 0}</span>
          <span className="c-info">提示 {report?.infos ?? 0}</span>
        </div>
        <button className="primary" disabled={busy} onClick={onCheck}>{busy ? '体检中…' : '重新体检'}</button>
      </div>
      <p className="meta-note">
        规则来自《质量手册》与总目录已确认的口径：R01 层级不跳级 · R02 七章体例 · R03 正文引用必须在参考文件章列出 ·
        R04 表单一号一名 · R05 编号版本写法 · R06 标题写成整句 · R07 空章 · R08 表单表结构 · R09 内容过薄。
      </p>
      {!!fixable.length && (
        <div className="fix-bar">
          <button className="primary" disabled={busy} onClick={() => onFix('all')}>一键修复全部（{fixable.length} 类）</button>
          {fixable.map((f) => (
            <button key={f} disabled={busy} onClick={() => onFix(f)} title={FIX_TEXT[f] ?? f}>
              只修：{FIX_TEXT[f]?.split(' → ')[0] ?? f}
            </button>
          ))}
        </div>
      )}
      <div className="issue-list">
        {!report && <p className="empty">点「重新体检」按规则逐条核对本文件。</p>}
        {report?.issues.length === 0 && <p className="empty good">规则全部通过，可以生成 DOCX。</p>}
        {report?.issues.map((it) => (
          <div key={it.id} className={`issue ${it.level}`} onClick={() => it.blockId && onLocate(it.blockId)}>
            <div className="issue-top">
              <span className={`tag ${it.level}`}>{LVL_TEXT[it.level]}</span>
              <span className="rule-no">{it.rule}</span>
              <strong>{it.msg}</strong>
              {it.fix && (
                <button className="mini" onClick={(e) => { e.stopPropagation(); onFix(it.fix); }}>修此类</button>
              )}
            </div>
            {it.detail && <div className="issue-detail">{it.detail}</div>}
          </div>
        ))}
      </div>
    </div>
  );
}

interface Clause { no: string; title: string; points: string[]; docs?: string[] }
interface ClauseGroup { name: string; clauses: Clause[] }

/** 条款库面板：107 号公告 + ISO 13485 的编写要点，检索后插入正文 */
export function ClausesPanel(props: { onInsert: (text: string) => void }) {
  const [groups, setGroups] = useState<ClauseGroup[]>([]);
  const [note, setNote] = useState('');
  const [q, setQ] = useState('');
  const [open, setOpen] = useState<string | null>(null);

  useEffect(() => {
    if (!inTauri()) return;
    invoke<string>('clause_library').then((raw) => {
      const data = JSON.parse(raw) as { note?: string; groups: ClauseGroup[] };
      setGroups(data.groups ?? []);
      setNote(data.note ?? '');
      setOpen(data.groups?.[0]?.name ?? null);
    }).catch(() => setGroups([]));
  }, []);

  const filtered = useMemo(() => {
    if (!q.trim()) return groups;
    const k = q.trim();
    return groups
      .map((g) => ({ ...g, clauses: g.clauses.filter((c) => (c.title + c.no + c.points.join('')).includes(k)) }))
      .filter((g) => g.clauses.length);
  }, [groups, q]);

  return (
    <div className="clauses-panel">
      <input className="ref-search" placeholder="搜条款号、标题或要点（如 清场 / 放行 / 8.5.2）"
        value={q} onChange={(e) => setQ(e.target.value)} />
      <p className="meta-note">{note || '新版规范（2025 年第 107 号）与 ISO 13485:2016 的编写要点。'}</p>
      {filtered.map((g) => (
        <div key={g.name} className="clause-group">
          <button className="group-head" onClick={() => setOpen(open === g.name ? null : g.name)}>
            {open === g.name ? '▾' : '▸'} {g.name}（{g.clauses.length}）
          </button>
          {open === g.name && g.clauses.map((c) => (
            <div key={c.no + c.title} className="clause">
              <div className="clause-top"><strong>{c.no}　{c.title}</strong></div>
              <ul>{c.points.map((p, i) => <li key={i}>{p}</li>)}</ul>
              {!!c.docs?.length && <div className="clause-docs">落地文件：{c.docs.join('、')}</div>}
              <div className="clause-actions">
                <button onClick={() => props.onInsert(`【${c.no}】${c.points[0] ?? c.title}`)}>插入首条要点</button>
                <button onClick={() => props.onInsert(`【${c.no}　${c.title}】${c.points.join('；')}。`)}>插入全部要点</button>
              </div>
            </div>
          ))}
        </div>
      ))}
      {!filtered.length && <p className="empty">条款库里没有匹配项</p>}
    </div>
  );
}

export interface LibItem {
  id: string; file: string; name: string; docNo: string; title: string;
  version: string; updated: string; size: number;
}

/** 本地文档库：所有在写的文件集中存放，随时打开继续改 */
export function LibraryModal(props: {
  onClose: () => void;
  onSaveCurrent: () => Promise<void>;
  onOpenContent: (raw: string) => void | Promise<void>;
  docTitle: string;
}) {
  const [items, setItems] = useState<LibItem[]>([]);
  const [dir, setDir] = useState('');
  const [msg, setMsg] = useState('');

  const reload = () => {
    if (!inTauri()) { setMsg('文档库只在桌面版可用'); return; }
    invoke<LibItem[]>('library_list').then(setItems).catch((e) => setMsg(String(e)));
    invoke<string>('library_dir_path').then(setDir).catch(() => undefined);
  };
  useEffect(reload, []);

  const open = async (it: LibItem) => {
    try {
      const raw = await invoke<string>('library_load', { id: it.file });
      props.onOpenContent(raw);
      props.onClose();
    } catch (e) { setMsg(`打开失败：${e}`); }
  };
  const del = async (it: LibItem) => {
    if (!window.confirm(`从文档库删除「${it.name}」？文件会移到 .backup 备份目录，可找回。`)) return;
    try { await invoke('library_delete', { id: it.file }); reload(); } catch (e) { setMsg(`删除失败：${e}`); }
  };

  return (
    <div className="picker-mask" onClick={props.onClose}>
      <div className="library" onClick={(e) => e.stopPropagation()}>
        <div className="lib-head">
          <strong>本地文档库</strong>
          <span>{items.length} 份</span>
          <div className="lib-actions">
            <button onClick={() => props.onSaveCurrent().then(reload)}>把当前文件存进库</button>
            <button onClick={() => invoke('library_open_dir').catch(() => undefined)}>打开目录</button>
            <button onClick={props.onClose}>关闭</button>
          </div>
        </div>
        {dir && <div className="lib-dir">{dir}</div>}
        {msg && <div className="lib-msg">{msg}</div>}
        <div className="lib-list">
          {items.map((it) => (
            <div key={it.id} className="lib-item" onClick={() => open(it)}>
              <div className="lib-name">{it.docNo}《{it.title || '未命名'}》<em>v{it.version}</em></div>
              <div className="lib-sub">{it.updated} · {(it.size / 1024).toFixed(0)} KB</div>
              <button className="danger" onClick={(e) => { e.stopPropagation(); del(it); }}>删</button>
            </div>
          ))}
          {!items.length && <p className="empty">库里还没有文件，编辑完点「把当前文件存进库」。</p>}
        </div>
      </div>
    </div>
  );
}
