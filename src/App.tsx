import { useEffect, useRef } from 'react';
import './style.css';

export default function App() {
  const booted = useRef(false);
  useEffect(() => {
    if (booted.current) return;
    booted.current = true;
    // viewer.ts 是命令式渲染引擎（three.js / dxf-viewer），挂载后初始化一次
    import('./viewer');
  }, []);

  return (
    <>
      <header id="topbar">
        <div className="brand">
          <div className="logo">QD</div>
          <div>
            <div className="title">荃鼎 CAD 预览原型</div>
            <div className="subtitle">Tauri 2 + React + Rust · STP 三维 · DWG / DXF 图纸 · 免费开源</div>
          </div>
        </div>
        <div className="actions">
          <button id="btn-open" className="primary">打开文件</button>
          <button id="btn-sample-stp">示例 STP</button>
          <button id="btn-sample-dwg">示例 DWG</button>
          <button id="btn-sample-dxf">示例 DXF</button>
          <input type="file" id="file-input" accept=".stp,.step,.iges,.igs,.dwg,.dxf" hidden />
        </div>
      </header>

      <div id="layout">
        <aside id="sidebar">
          <section>
            <h3>文件信息</h3>
            <div id="file-info" className="info">
              尚未打开文件<br />把 STP / DWG / DXF 文件拖到右侧窗口，或点「打开文件」。
            </div>
          </section>
          <section id="controls-3d" hidden>
            <h3>三维显示</h3>
            <label><input type="checkbox" id="opt-edges" defaultChecked /> 显示边线</label>
            <label><input type="checkbox" id="opt-wireframe" /> 线框模式</label>
            <label><input type="checkbox" id="opt-grid" defaultChecked /> 显示网格地面</label>
            <label><input type="checkbox" id="opt-rotate" /> 自动旋转</label>
            <div className="btn-row">
              <button id="btn-fit-3d">适应窗口</button>
              <button id="btn-measure">两点测距</button>
            </div>
            <div id="measure-result" className="hint"></div>
          </section>
          <section id="controls-2d" hidden>
            <h3>图纸显示</h3>
            <label><input type="checkbox" id="opt-dark" defaultChecked /> 深色背景</label>
            <div className="btn-row">
              <button id="btn-fit-2d">适应窗口</button>
              <button id="btn-download-dxf" hidden>保存转换的 DXF</button>
            </div>
          </section>
          <section id="list-section" hidden>
            <h3 id="list-title">零件</h3>
            <div className="btn-row">
              <button id="btn-show-all">全部显示</button>
              <button id="btn-hide-all">全部隐藏</button>
            </div>
            <ul id="item-list"></ul>
          </section>
          <section className="tech">
            <h3>技术构成（开源）</h3>
            <p>桌面壳：Tauri 2（Rust 后端）+ React</p>
            <p>STP：OpenCascade (occt-import-js, LGPL) + three.js (MIT)</p>
            <p>DWG：LibreDWG (GPL-3.0) 转 DXF + dxf-viewer (MPL-2.0)</p>
            <p>全部在本机离线解析，文件不上传。</p>
          </section>
        </aside>

        <main id="viewport-wrap">
          <div id="viewport"></div>
          <div id="drop-hint">
            <div className="drop-box">
              <div className="drop-title">拖入 STP / DWG / DXF 文件预览</div>
              <div className="drop-sub">也可以点上方「示例」按钮先看效果</div>
            </div>
          </div>
          <div id="loading" hidden>
            <div className="spinner"></div>
            <div id="loading-text">正在解析…</div>
          </div>
          <div id="statusbar">就绪</div>
        </main>
      </div>
    </>
  );
}
