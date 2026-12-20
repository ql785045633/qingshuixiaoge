// @ts-nocheck
import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { DxfViewer } from 'dxf-viewer';
import { invoke } from '@tauri-apps/api/core';
import { open as dialogOpen, save as dialogSave } from '@tauri-apps/plugin-dialog';
import { getCurrentWebview } from '@tauri-apps/api/webview';
const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;


const $ = (id) => document.getElementById(id);
const viewport = $('viewport');
const wrap = $('viewport-wrap');
const statusbar = $('statusbar');
const base = import.meta.env.BASE_URL || './';
const asset = (p) => new URL(p, new URL(base, location.href)).href;

function setStatus(text) { statusbar.textContent = text; }
function setLoading(show, text) {
  $('loading').hidden = !show;
  if (text) $('loading-text').textContent = text;
}
function fmtSize(n) {
  if (n < 1024) return n + ' B';
  if (n < 1024 * 1024) return (n / 1024).toFixed(1) + ' KB';
  return (n / 1024 / 1024).toFixed(2) + ' MB';
}
function setFileInfo(html) { $('file-info').innerHTML = html; }

/* ---------------- 3D (STP) ---------------- */
let renderer3d = null, scene3d = null, camera3d = null, controls3d = null;
let modelGroup = null, gridHelper = null, rafId = null;
let partMeshes = []; // {name, mesh, edges}
let measureMode = false, measurePoints = [], measureGroup = null;
let selected = null;

function init3d() {
  if (renderer3d) return;
  renderer3d = new THREE.WebGLRenderer({ antialias: true });
  renderer3d.setPixelRatio(window.devicePixelRatio);
  viewport.appendChild(renderer3d.domElement);
  scene3d = new THREE.Scene();
  scene3d.background = new THREE.Color('#20262e');
  camera3d = new THREE.PerspectiveCamera(45, 1, 0.1, 100000);
  camera3d.position.set(160, 120, 200);
  controls3d = new OrbitControls(camera3d, renderer3d.domElement);
  controls3d.enableDamping = true;
  scene3d.add(new THREE.HemisphereLight(0xffffff, 0x33404f, 1.15));
  const dir = new THREE.DirectionalLight(0xffffff, 1.6);
  dir.position.set(1, 2, 1.5);
  scene3d.add(dir);
  const dir2 = new THREE.DirectionalLight(0xdfeaff, 0.5);
  dir2.position.set(-1.5, -0.5, -1);
  scene3d.add(dir2);
  gridHelper = new THREE.GridHelper(400, 40, 0x3d4c5e, 0x2c3745);
  gridHelper.visible = $('opt-grid').checked;
  scene3d.add(gridHelper);
  measureGroup = new THREE.Group();
  scene3d.add(measureGroup);
  const resize = () => {
    const w = viewport.clientWidth, h = viewport.clientHeight;
    if (!w || !h) return;
    renderer3d.setSize(w, h);
    camera3d.aspect = w / h;
    camera3d.updateProjectionMatrix();
  };
  new ResizeObserver(resize).observe(viewport);
  resize();
  renderer3d.domElement.addEventListener('pointerdown', onCanvasPick);
  const loop = () => {
    rafId = requestAnimationFrame(loop);
    controls3d.autoRotate = $('opt-rotate').checked;
    controls3d.update();
    renderer3d.render(scene3d, camera3d);
  };
  loop();
}

function dispose3dModel() {
  if (modelGroup) {
    modelGroup.traverse((o) => {
      if (o.geometry) o.geometry.dispose();
      if (o.material) o.material.dispose();
    });
    scene3d.remove(modelGroup);
    modelGroup = null;
  }
  partMeshes = [];
  selected = null;
  clearMeasure();
}

function fit3d() {
  if (!modelGroup) return;
  const box = new THREE.Box3().setFromObject(modelGroup);
  const center = box.getCenter(new THREE.Vector3());
  const size = box.getSize(new THREE.Vector3());
  const radius = Math.max(size.x, size.y, size.z) / 2 || 50;
  const dist = radius / Math.tan(THREE.MathUtils.degToRad(camera3d.fov / 2)) * 1.35;
  const dir = new THREE.Vector3(1, 0.7, 1.2).normalize();
  camera3d.position.copy(center).addScaledVector(dir, dist);
  camera3d.near = Math.max(dist / 1000, 0.01);
  camera3d.far = dist * 100;
  camera3d.updateProjectionMatrix();
  controls3d.target.copy(center);
  controls3d.update();
  if (gridHelper) {
    const g = Math.ceil(Math.max(size.x, size.z) * 1.6 / 10) * 10 || 400;
    gridHelper.scale.setScalar(g / 400);
    gridHelper.position.set(center.x, box.min.y - size.y * 0.02, center.z);
  }
  return { box, size, center };
}

const palette = [0x9db8d2, 0xd2b48c, 0xa8c3a0, 0xc9a0a0, 0xb0a6c9, 0x93c4c0, 0xd6cf9e, 0xb5b5b5];

async function loadStp(file, buffer) {
  init3d();
  showMode('3d');
  setLoading(true, '正在解析 STEP 模型（OpenCascade）…');
  const t0 = performance.now();
  const kind = /\.igs$|\.iges$/i.test(file.name) ? 'iges' : 'step';
  const worker = new Worker(new URL('./stp-worker.ts', import.meta.url), { type: 'module' });
  const result = await new Promise((resolve) => {
    worker.onmessage = (e) => resolve(e.data);
    worker.onerror = (e) => resolve({ ok: false, error: e.message || 'Worker 错误' });
    worker.postMessage(
      { buffer, wasmUrl: asset('wasm/occt-import-js.wasm'), kind },
      [buffer]);
  });
  worker.terminate();
  setLoading(false);
  if (!result.ok) throw new Error(result.error);

  dispose3dModel();
  modelGroup = new THREE.Group();
  let totalTris = 0;
  result.meshes.forEach((m, i) => {
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.BufferAttribute(new Float32Array(m.position), 3));
    if (m.normal) geo.setAttribute('normal', new THREE.BufferAttribute(new Float32Array(m.normal), 3));
    else geo.computeVertexNormals();
    geo.setIndex(new THREE.BufferAttribute(new Uint32Array(m.index), 1));
    const color = m.color
      ? new THREE.Color(m.color[0], m.color[1], m.color[2])
      : new THREE.Color(palette[i % palette.length]);
    const mat = new THREE.MeshStandardMaterial({
      color, metalness: 0.15, roughness: 0.55, side: THREE.DoubleSide,
      wireframe: $('opt-wireframe').checked,
    });
    const mesh = new THREE.Mesh(geo, mat);
    mesh.userData.partName = m.name;
    const edges = new THREE.LineSegments(
      new THREE.EdgesGeometry(geo, 25),
      new THREE.LineBasicMaterial({ color: 0x1a222c, transparent: true, opacity: 0.35 }));
    edges.visible = $('opt-edges').checked;
    mesh.add(edges);
    modelGroup.add(mesh);
    partMeshes.push({ name: m.name, mesh, edges, colorHex: '#' + color.getHexString() });
    totalTris += m.index.length / 3;
  });
  scene3d.add(modelGroup);
  const fit = fit3d();
  const ms = Math.round(performance.now() - t0);
  const s = fit.size;
  setFileInfo(
    `<b>${file.name}</b><br>类型：STEP 三维模型<br>大小：${fmtSize(file.size)}<br>` +
    `零件：${partMeshes.length} 个 · 三角面：${totalTris.toLocaleString()}<br>` +
    `外形尺寸：${s.x.toFixed(1)} × ${s.y.toFixed(1)} × ${s.z.toFixed(1)} mm<br>解析耗时：${ms} ms`);
  buildItemList('零件（点击名称定位高亮）', partMeshes.map((p, i) => ({
    label: p.name, color: p.colorHex, checked: true,
    onToggle: (v) => { p.mesh.visible = v; },
    onClick: () => selectPart(i),
  })));
  setStatus('左键旋转 · 滚轮缩放 · 右键平移 · 点击零件查看名称');
}

function selectPart(i) {
  if (selected) selected.mesh.material.emissive?.setHex(0x000000);
  selected = partMeshes[i];
  if (selected) {
    selected.mesh.material.emissive = new THREE.Color(0x14509e);
    selected.mesh.material.emissiveIntensity = 0.45;
    setStatus('零件：' + selected.name);
  }
}

function clearMeasure() {
  measurePoints = [];
  if (measureGroup) measureGroup.clear();
  $('measure-result').textContent = '';
}

function onCanvasPick(e) {
  if (!modelGroup || e.button !== 0) return;
  const rect = renderer3d.domElement.getBoundingClientRect();
  const mouse = new THREE.Vector2(
    ((e.clientX - rect.left) / rect.width) * 2 - 1,
    -((e.clientY - rect.top) / rect.height) * 2 + 1);
  const ray = new THREE.Raycaster();
  ray.setFromCamera(mouse, camera3d);
  const hits = ray.intersectObjects(partMeshes.filter((p) => p.mesh.visible).map((p) => p.mesh), false);
  if (!hits.length) return;
  if (measureMode) {
    const pt = hits[0].point.clone();
    measurePoints.push(pt);
    const dot = new THREE.Mesh(
      new THREE.SphereGeometry(1.2, 16, 16),
      new THREE.MeshBasicMaterial({ color: 0xff5533, depthTest: false }));
    // scale dot relative to model size
    const box = new THREE.Box3().setFromObject(modelGroup);
    const r = box.getSize(new THREE.Vector3()).length() / 150;
    dot.scale.setScalar(Math.max(r, 0.2));
    dot.position.copy(pt);
    measureGroup.add(dot);
    if (measurePoints.length === 2) {
      const d = measurePoints[0].distanceTo(measurePoints[1]);
      const line = new THREE.Line(
        new THREE.BufferGeometry().setFromPoints(measurePoints),
        new THREE.LineBasicMaterial({ color: 0xff5533, depthTest: false }));
      measureGroup.add(line);
      $('measure-result').textContent = `测距结果：${d.toFixed(2)} mm（再点两点重新测量）`;
      setStatus(`两点距离 ${d.toFixed(2)} mm`);
      measurePoints = [];
    } else {
      $('measure-result').textContent = '已选第 1 点，再点第 2 点…';
    }
    return;
  }
  const idx = partMeshes.findIndex((p) => p.mesh === hits[0].object);
  if (idx >= 0) selectPart(idx);
}

/* ---------------- 2D (DWG / DXF) ---------------- */
let dxfViewer = null;
let lastConvertedDxf = null; // {name, bytes}

async function loadDwg(file, buffer) {
  setLoading(true, '正在用 LibreDWG 解析 DWG 并转换为 DXF…');
  const t0 = performance.now();
  await new Promise((r) => setTimeout(r, 30)); // let loading paint
  const { LibreDwg } = await import('@mlightcad/libredwg-web');
  if (!loadDwg.instance) {
    loadDwg.instance = await LibreDwg.create(asset('wasm').replace(/\/$/, ''));
  }
  const dxfBytes = loadDwg.instance.dwg_write_dxf(buffer);
  if (!dxfBytes) {
    setLoading(false);
    throw new Error('LibreDWG 转换失败：文件可能损坏、加密，或包含暂不支持的对象。');
  }
  lastConvertedDxf = { name: file.name.replace(/\.dwg$/i, '') + '.dxf', bytes: dxfBytes };
  const convMs = Math.round(performance.now() - t0);
  await loadDxfBytes(file, dxfBytes, `DWG 图纸（LibreDWG 转换 ${convMs} ms）`);
}

async function loadDxfBytes(file, bytes, typeLabel) {
  showMode('2d');
  setLoading(true, '正在渲染图纸…');
  const t0 = performance.now();
  if (dxfViewer) { dxfViewer.Destroy(); dxfViewer = null; }
  viewport.innerHTML = '';
  const dark = $('opt-dark').checked;
  dxfViewer = new DxfViewer(viewport, {
    autoResize: true,
    clearColor: new THREE.Color(dark ? '#20262e' : '#ffffff'),
    colorCorrection: true,
    blackWhiteInversion: true,
  });
  const blob = new Blob([bytes], { type: 'application/dxf' });
  const url = URL.createObjectURL(blob);
  try {
    await dxfViewer.Load({
      url,
      fonts: [asset('fonts/noto-sc-subset.otf')],
      workerFactory: () => new Worker(new URL('./dxf-worker.ts', import.meta.url), { type: 'module' }),
      progressCbk: (phase, processed, total) => {
        if (total > 0) setLoading(true, `正在渲染图纸… ${Math.round(processed / total * 100)}%`);
      },
    });
  } finally {
    URL.revokeObjectURL(url);
    setLoading(false);
  }
  const bounds = dxfViewer.GetBounds();
  if (bounds) dxfViewer.FitView(bounds.minX, bounds.maxX, bounds.minY, bounds.maxY, 0.06);
  const layers = dxfViewer.GetLayers(true);
  const ms = Math.round(performance.now() - t0);
  const w = bounds ? (bounds.maxX - bounds.minX) : 0;
  const h = bounds ? (bounds.maxY - bounds.minY) : 0;
  setFileInfo(
    `<b>${file.name}</b><br>类型：${typeLabel}<br>大小：${fmtSize(file.size)}<br>` +
    `图层：${layers.length} 个<br>图幅范围：${w.toFixed(1)} × ${h.toFixed(1)}（图纸单位）<br>渲染耗时：${ms} ms`);
  buildItemList('图层', layers.map((l) => ({
    label: l.displayName || l.name,
    color: l.color != null ? '#' + new THREE.Color(l.color).getHexString() : null,
    checked: l.visible !== false,
    onToggle: (v) => { dxfViewer.ShowLayer(l.name, v); dxfViewer.Render(); },
  })));
  $('btn-download-dxf').hidden = !lastConvertedDxf;
  setStatus('拖动平移 · 滚轮缩放 · 左侧可开关图层（图纸空间/布局暂不显示，只显示模型空间）');
}

/* ---------------- shared UI ---------------- */
let currentMode = null;
function showMode(mode) {
  currentMode = mode;
  $('drop-hint').style.display = 'none';
  $('controls-3d').hidden = mode !== '3d';
  $('controls-2d').hidden = mode !== '2d';
  if (mode === '3d') {
    if (dxfViewer) { dxfViewer.Destroy(); dxfViewer = null; viewport.innerHTML = ''; renderer3d = null; }
    init3d();
    if (renderer3d) renderer3d.domElement.style.display = '';
  } else {
    if (renderer3d) renderer3d.domElement.style.display = 'none';
  }
}

function buildItemList(title, items) {
  $('list-section').hidden = false;
  $('list-title').textContent = title;
  const ul = $('item-list');
  ul.innerHTML = '';
  items.forEach((item) => {
    const li = document.createElement('li');
    const label = document.createElement('label');
    const cb = document.createElement('input');
    cb.type = 'checkbox';
    cb.checked = item.checked;
    cb.addEventListener('change', () => item.onToggle(cb.checked));
    label.appendChild(cb);
    if (item.color) {
      const sw = document.createElement('span');
      sw.className = 'swatch';
      sw.style.background = item.color;
      label.appendChild(sw);
    }
    const span = document.createElement('span');
    span.textContent = item.label;
    if (item.onClick) {
      span.style.cursor = 'pointer';
      span.addEventListener('click', (e) => { e.preventDefault(); item.onClick(); });
    }
    label.appendChild(span);
    li.appendChild(label);
    ul.appendChild(li);
  });
  $('btn-show-all').onclick = () => ul.querySelectorAll('input').forEach((cb) => {
    if (!cb.checked) { cb.checked = true; cb.dispatchEvent(new Event('change')); }
  });
  $('btn-hide-all').onclick = () => ul.querySelectorAll('input').forEach((cb) => {
    if (cb.checked) { cb.checked = false; cb.dispatchEvent(new Event('change')); }
  });
}

async function openFile(file) {
  const ext = (file.name.split('.').pop() || '').toLowerCase();
  try {
    setStatus('正在打开 ' + file.name + ' …');
    const buffer = file.buffer ? file.buffer : await file.arrayBuffer();
    if (['stp', 'step', 'igs', 'iges'].includes(ext)) {
      lastConvertedDxf = null;
      await loadStp(file, buffer);
    } else if (ext === 'dwg') {
      await loadDwg(file, buffer);
    } else if (ext === 'dxf') {
      lastConvertedDxf = null;
      await loadDxfBytes(file, new Uint8Array(buffer), 'DXF 图纸');
    } else {
      throw new Error('不支持的格式：.' + ext + '（支持 STP / STEP / IGES / DWG / DXF）');
    }
  } catch (err) {
    setLoading(false);
    setStatus('打开失败：' + err.message);
    setFileInfo('<b>' + file.name + '</b><br>打开失败：' + err.message);
  }
}

async function openSample(path, name) {
  setLoading(true, '正在加载示例文件…');
  try {
    const res = await fetch(asset(path));
    if (!res.ok) throw new Error('示例文件加载失败 ' + res.status);
    const blob = await res.blob();
    await openFile(new File([blob], name));
  } catch (err) {
    setLoading(false);
    setStatus('示例加载失败：' + err.message);
  }
}

$('btn-open').addEventListener('click', async () => {
  if (!isTauri) { $('file-input').click(); return; }
  try {
    const path = await dialogOpen({
      multiple: false,
      filters: [{ name: 'CAD 文件', extensions: ['stp', 'step', 'igs', 'iges', 'dwg', 'dxf'] }],
    });
    if (!path) return;
    await openPath(path);
  } catch (err) {
    setStatus('打开文件失败：' + err.message);
  }
});

async function openPath(path) {
  const name = path.split(/[\\/]/).pop();
  setStatus('Rust 后端读取文件：' + path);
  const data = await invoke('read_file_bytes', { path });
  const buffer = data instanceof ArrayBuffer ? data : new Uint8Array(data).buffer;
  await openFile({ name, size: buffer.byteLength, buffer });
}
$('file-input').addEventListener('change', (e) => {
  if (e.target.files[0]) openFile(e.target.files[0]);
  e.target.value = '';
});
$('btn-sample-stp').addEventListener('click', () => openSample('samples/sample.stp', '示例装配体.stp'));
$('btn-sample-dwg').addEventListener('click', () => openSample('samples/sample.dwg', '示例图纸.dwg'));
$('btn-sample-dxf').addEventListener('click', () => openSample('samples/sample.dxf', '中性电极板示例.dxf'));

for (const ev of ['dragenter', 'dragover']) {
  wrap.addEventListener(ev, (e) => { e.preventDefault(); wrap.classList.add('dragging'); });
}
for (const ev of ['dragleave', 'drop']) {
  wrap.addEventListener(ev, (e) => { e.preventDefault(); wrap.classList.remove('dragging'); });
}
wrap.addEventListener('drop', (e) => {
  const f = e.dataTransfer.files[0];
  if (f) openFile(f);
});

$('opt-edges').addEventListener('change', (e) =>
  partMeshes.forEach((p) => { p.edges.visible = e.target.checked; }));
$('opt-wireframe').addEventListener('change', (e) =>
  partMeshes.forEach((p) => { p.mesh.material.wireframe = e.target.checked; }));
$('opt-grid').addEventListener('change', (e) => {
  if (gridHelper) gridHelper.visible = e.target.checked;
});
$('opt-grid').addEventListener('change', (e) => { if (gridHelper) gridHelper.visible = e.target.checked; });
$('btn-fit-3d').addEventListener('click', fit3d);
$('btn-measure').addEventListener('click', () => {
  measureMode = !measureMode;
  $('btn-measure').classList.toggle('active', measureMode);
  clearMeasure();
  $('measure-result').textContent = measureMode ? '测距模式：在模型上点两个点' : '';
  if (controls3d) controls3d.enabled = !measureMode;
});
$('opt-dark').addEventListener('change', (e) => {
  if (dxfViewer) {
    dxfViewer.SetClearColor(new THREE.Color(e.target.checked ? '#20262e' : '#ffffff'));
    dxfViewer.Render();
  }
});
$('btn-fit-2d').addEventListener('click', () => {
  if (!dxfViewer) return;
  const b = dxfViewer.GetBounds();
  if (b) { dxfViewer.FitView(b.minX, b.maxX, b.minY, b.maxY, 0.06); dxfViewer.Render(); }
});
$('btn-download-dxf').addEventListener('click', async () => {
  if (!lastConvertedDxf) return;
  if (isTauri) {
    try {
      const path = await dialogSave({
        defaultPath: lastConvertedDxf.name,
        filters: [{ name: 'DXF 图纸', extensions: ['dxf'] }],
      });
      if (!path) return;
      await invoke('save_file_bytes', { path, contents: Array.from(lastConvertedDxf.bytes) });
      setStatus('已保存转换后的 DXF：' + path);
    } catch (err) {
      setStatus('保存失败：' + err.message);
    }
    return;
  }
  const url = URL.createObjectURL(new Blob([lastConvertedDxf.bytes], { type: 'application/dxf' }));
  const a = document.createElement('a');
  a.href = url;
  a.download = lastConvertedDxf.name;
  a.click();
  URL.revokeObjectURL(url);
});

// Tauri 原生拖放：拿到真实路径，交给 Rust 后端读取（大文件不走 WebView 文件对象）
if (isTauri) {
  getCurrentWebview().onDragDropEvent(async (event) => {
    if (event.payload.type === 'over') wrap.classList.add('dragging');
    if (event.payload.type === 'leave') wrap.classList.remove('dragging');
    if (event.payload.type === 'drop') {
      wrap.classList.remove('dragging');
      const path = event.payload.paths && event.payload.paths[0];
      if (path) {
        try { await openPath(path); }
        catch (err) { setStatus('打开失败：' + err.message); }
      }
    }
  }).catch(() => {});
  invoke('backend_info')
    .then((info) => setStatus('就绪 · Rust 后端已连接（' + info + '）· 拖入 STP / DWG / DXF 文件预览'))
    .catch(() => setStatus('就绪 · 拖入 STP / DWG / DXF 文件预览'));
}
