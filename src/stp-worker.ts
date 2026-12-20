// @ts-nocheck
import occtimportjs from 'occt-import-js';

let occtPromise = null;

self.onmessage = async (e) => {
  const { buffer, wasmUrl, kind } = e.data;
  try {
    if (!occtPromise) {
      occtPromise = occtimportjs({ locateFile: () => wasmUrl });
    }
    const occt = await occtPromise;
    const bytes = new Uint8Array(buffer);
    const result = kind === 'iges'
      ? occt.ReadIgesFile(bytes, null)
      : occt.ReadStepFile(bytes, null);
    if (!result || !result.success || !result.meshes || result.meshes.length === 0) {
      self.postMessage({ ok: false, error: 'OpenCascade 解析失败，文件可能损坏或不是有效的 STEP/IGES。' });
      return;
    }
    // occt-import-js 返回的是普通 JS 数组，必须先转 TypedArray 才能 transfer
    const meshes = result.meshes.map((m) => ({
      name: m.name || '零件',
      color: m.color || null,
      position: new Float32Array(m.attributes.position.array),
      normal: m.attributes.normal ? new Float32Array(m.attributes.normal.array) : null,
      index: new Uint32Array(m.index.array),
    }));
    const transfer = [];
    for (const m of meshes) {
      transfer.push(m.position.buffer, m.index.buffer);
      if (m.normal) transfer.push(m.normal.buffer);
    }
    self.postMessage({ ok: true, meshes }, transfer);
  } catch (err) {
    self.postMessage({ ok: false, error: String(err && err.message ? err.message : err) });
  }
};
