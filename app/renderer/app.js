/* FileForge - interfaz Electron */
const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];
const pathApi = window.api.path;

const IMAGE_EXTS = ['png', 'jpg', 'jpeg', 'ico', 'bmp', 'gif', 'tif', 'tiff', 'webp', 'tga', 'dds', 'qoi'];
const OFFICE_EXTS = ['doc', 'docx', 'rtf', 'odt', 'xls', 'xlsx', 'csv', 'ods', 'ppt', 'pptx', 'odp'];

const extOf = (p) => pathApi.extname(p).toLowerCase().replace('.', '');
const stemOf = (p) => pathApi.parse(p).name;
const isImage = (ext) => IMAGE_EXTS.includes(ext);
const isOffice = (ext) => OFFICE_EXTS.includes(ext);

const escapeHtml = (value) =>
  String(value).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

function fileUrl(p) {
  const norm = String(p).replace(/\\/g, '/');
  const parts = norm.split('/');
  return 'file:///' + parts.map((seg, i) => (i === 0 && /^[A-Za-z]:$/.test(seg) ? seg : encodeURIComponent(seg))).join('/');
}

/* ---------- utilidades UI ---------- */
let toastTimer = null;
function toast(message, type = 'info', autoClose = 4000) {
  const el = $('#toast');
  el.textContent = message;
  el.className = `toast show ${type}`;
  clearTimeout(toastTimer);
  if (autoClose > 0) {
    toastTimer = setTimeout(() => { el.className = 'toast'; }, autoClose);
  }
}

async function runCore(args) {
  const res = await window.api.runCore(args);
  if (!res || !res.ok) throw new Error(res?.error || 'Error desconocido del núcleo');
  return res.result;
}

function setButtonLoading(btn, loading) {
  if (loading) {
    btn.classList.add('loading');
    btn.disabled = true;
  } else {
    btn.classList.remove('loading');
    btn.disabled = false;
  }
}

async function withBusy(btn, fn) {
  setButtonLoading(btn, true);
  try { return await fn(); } finally { setButtonLoading(btn, false); }
}

function confirmDelete() {
  return window.confirm('¿Estás seguro de eliminar las páginas seleccionadas? Esta acción no se deshace.');
}

/* ---------- Historial de operaciones ---------- */
const historyState = { entries: [], loaded: false };

async function historyLoad() {
  if (historyState.loaded) return historyState.entries;
  try {
    historyState.entries = await window.api.history.list() || [];
    historyState.loaded = true;
  } catch {
    historyState.entries = [];
  }
  renderHistoryPanel();
  return historyState.entries;
}

async function historyAdd(entry) {
  try {
    await window.api.history.add(entry);
    await historyLoad();
  } catch { /* no bloquear UI si falla el historial */ }
}

async function historyClear() {
  try {
    await window.api.history.clear();
    historyState.entries = [];
    renderHistoryPanel();
  } catch { /* no bloquear UI */ }
}

function renderHistoryPanel() {
  const container = $('#historyList');
  if (!container) return;
  if (historyState.entries.length === 0) {
    container.innerHTML = '<div class="history-empty">Sin operaciones recientes</div>';
    return;
  }
  container.innerHTML = historyState.entries
    .map((e) => {
      const time = new Date(e.ts || 0).toLocaleString();
      const icon = e.ok ? '✓' : '✕';
      const cls = e.ok ? 'history-ok' : 'history-err';
      return `
        <div class="history-item ${cls}">
          <div class="history-meta">
            <span class="history-tool">${escapeHtml(e.tool || '')}</span>
            <span class="history-time">${time}</span>
          </div>
          <div class="history-path" title="${escapeHtml(e.output || '')}">${escapeHtml(e.output || e.input || '')}</div>
          <div class="history-status">${escapeHtml(e.ok ? 'Éxito' : (e.error || 'Error'))}</div>
        </div>`;
    })
    .join('');
}

function historyRecord(tool, input, output, ok, error) {
  historyAdd({
    id: Date.now().toString(36) + Math.random().toString(36).slice(2),
    tool,
    input,
    output: output || null,
    ok,
    error: error || null,
    ts: new Date().toISOString(),
  });
}

function renderResults(selector, results) {
  const box = $(selector);
  box.innerHTML = results
    .map((r) => {
      const reveal = r.out ? `<button class="btn tiny" data-reveal="${escapeHtml(r.out)}">Abrir carpeta</button>` : '';
      return `<div class="result ${r.ok ? 'ok' : 'err'}"><span>${r.ok ? '✓' : '✕'}</span><div>${escapeHtml(r.msg)}</div>${reveal}</div>`;
    })
    .join('');
  const firstOut = results.find((r) => r.ok && r.out);
  if (firstOut) setPreview('after', firstOut.out);
}

function setupDrop(el, onFiles) {
  ['dragenter', 'dragover'].forEach((ev) =>
    el.addEventListener(ev, (e) => { e.preventDefault(); e.stopPropagation(); el.classList.add('over'); }),
  );
  ['dragleave', 'drop'].forEach((ev) =>
    el.addEventListener(ev, (e) => {
      e.preventDefault();
      e.stopPropagation();
      if (ev === 'dragleave' && el.contains(e.relatedTarget)) return;
      el.classList.remove('over');
    }),
  );
  el.addEventListener('drop', (e) => {
    const files = [...e.dataTransfer.files].map((f) => window.api.getPathForFile(f)).filter(Boolean);
    if (files.length) onFiles(files);
  });
}

window.addEventListener('dragover', (e) => e.preventDefault());
window.addEventListener('drop', (e) => e.preventDefault());

document.addEventListener('click', (e) => {
  const btn = e.target.closest('[data-reveal]');
  if (btn) window.api.reveal(btn.dataset.reveal);
});

/* ---------- Accesibilidad: teclado global ---------- */
document.addEventListener('keydown', (e) => {
  const active = document.activeElement;
  if (!active) return;
  if (e.key === 'Enter' || e.key === ' ') {
    if (active.matches('button')) {
      e.preventDefault();
      active.click();
    }
  }
});

/* ---------- navegación ---------- */
$$('#nav .nav-item').forEach((btn) =>
  btn.addEventListener('click', () => {
    $$('#nav .nav-item').forEach((b) => b.classList.toggle('active', b === btn));
    $$('.panel').forEach((p) => p.classList.toggle('active', p.dataset.panel === btn.dataset.tool));
  }),
);

/* ---------- CONVERTIR ---------- */
const convertState = { files: [], outdir: null };

function renderConvertFiles() {
  const list = $('#convertFiles');
  list.innerHTML = convertState.files
    .map(
      (f, i) => `
      <div class="file-row">
        <span class="badge">${escapeHtml(extOf(f) || '?')}</span>
        <span class="fname" title="${escapeHtml(f)}">${escapeHtml(pathApi.basename(f))}</span>
        <span class="fdir">${escapeHtml(pathApi.dirname(f))}</span>
        <button class="icon-btn" data-remove="${i}" title="Quitar" aria-label="Quitar ${escapeHtml(pathApi.basename(f))}">✕</button>
      </div>`,
    )
    .join('');
}

function addConvertFiles(files) {
  for (const f of files) if (!convertState.files.includes(f)) convertState.files.push(f);
  renderConvertFiles();
  setPreview('before', convertState.files[0]);
}

$('#convertFiles').addEventListener('click', (e) => {
  const btn = e.target.closest('[data-remove]');
  if (!btn) return;
  convertState.files.splice(Number(btn.dataset.remove), 1);
  renderConvertFiles();
});

$('#convertPick').addEventListener('click', async () => {
  const files = await window.api.pickFiles({
    filters: [
      { name: 'Archivos compatibles', extensions: ['pdf', ...OFFICE_EXTS, ...IMAGE_EXTS] },
      { name: 'Todos los archivos', extensions: ['*'] },
    ],
  });
  addConvertFiles(files);
});
setupDrop($('#convertDrop'), addConvertFiles);

$('#convertOutdirPick').addEventListener('click', async () => {
  const dir = await window.api.pickDir();
  if (dir) { convertState.outdir = dir; $('#convertOutdir').value = dir; }
});

$('#convertFormat').addEventListener('change', () => {
  const fmt = $('#convertFormat').value;
  $('#widthOption').style.display = ['png', 'jpg'].includes(fmt) ? '' : 'none';
});

$('#convertRun').addEventListener('click', () =>
  withBusy($('#convertRun'), async () => {
    const files = convertState.files;
    if (!files.length) { toast('Añade al menos un archivo', 'error'); return; }

    const fmt = $('#convertFormat').value;
    const outdir = convertState.outdir || pathApi.dirname(files[0]);
    const width = $('#convertWidth').value || '1600';
    const imageInputs = files.filter((f) => isImage(extOf(f)));
    const results = [];
    let imagePdfDone = false;

    for (const file of files) {
      const ext = extOf(file);
      try {
        if (isOffice(ext)) {
          const out = pathApi.join(outdir, stemOf(file) + '.pdf');
          const r = await runCore(['office', 'to-pdf', '--input', file, '--output', out]);
          results.push({ ok: true, msg: `PDF creado: ${r.output || out}`, out: r.output || out });
        } else if (isImage(ext)) {
          if (fmt === 'pdf') {
            if (imagePdfDone) continue;
            imagePdfDone = true;
            const out = pathApi.join(outdir, (imageInputs.length > 1 ? 'imagenes' : stemOf(file)) + '.pdf');
            const r = await runCore(['img', 'to-pdf', ...imageInputs.flatMap((f) => ['--input', f]), '--output', out]);
            results.push({ ok: true, msg: `${r.pages} imagen(es) → ${r.output || out}`, out: r.output || out });
          } else {
            const out = pathApi.join(outdir, stemOf(file) + '.' + fmt);
            await runCore(['img', 'convert', '--input', file, '--output', out, '--format', fmt]);
            results.push({ ok: true, msg: out, out });
          }
        } else if (ext === 'pdf') {
          if (fmt === 'txt') {
            const out = pathApi.join(outdir, stemOf(file) + '.txt');
            const r = await runCore(['pdf', 'text', '--input', file, '--output', out]);
            results.push({ ok: true, msg: `Texto extraído (${r.chars} caracteres) → ${out}`, out });
          } else if (['png', 'jpg'].includes(fmt)) {
            const pagesDir = pathApi.join(outdir, stemOf(file) + '_paginas');
            const r = await runCore(['pdf', 'images', '--input', file, '--outdir', pagesDir, '--format', fmt, '--width', width]);
            results.push({ ok: true, msg: `${r.outputs.length} página(s) → ${pagesDir}`, out: pagesDir });
          } else if (fmt === 'pdf') {
            results.push({ ok: true, msg: `Ya es PDF: ${file}`, out: file });
          } else {
            throw new Error('Un PDF solo se puede convertir a PNG, JPG o TXT');
          }
        } else {
          throw new Error('Tipo de archivo no soportado');
        }
      } catch (err) {
        results.push({ ok: false, msg: `${pathApi.basename(file)}: ${err.message}` });
      }
    }
    renderResults('#convertResults', results);
    toast(results.some((r) => !r.ok) ? 'Conversión terminada con errores' : 'Conversión terminada', results.some((r) => !r.ok) ? 'error' : 'ok');
    const anyOk = results.some((r) => r.ok);
    const anyErr = results.some((r) => !r.ok);
    historyRecord('convert', convertState.files.join('; '), results.filter((r) => r.ok).map((r) => r.out).join('; '), anyOk, anyErr ? 'Algunos archivos fallaron' : null);
  }),
);

/* ---------- ORGANIZAR ---------- */
const orgState = { file: null, pages: [], original: null };

function renderOrganize() {
  const grid = $('#orgPages');
  grid.innerHTML = '';
  orgState.pages.forEach((p, i) => {
    const card = document.createElement('div');
    card.className = 'page-card';
    card.draggable = true;
    card.dataset.index = i;
    card.innerHTML = `
      <div class="page-thumb"><img src="${fileUrl(p.thumb)}" style="transform: rotate(${p.rotation}deg)" alt="Página ${p.src}" /></div>
      <div class="page-meta">
        <span class="page-num">Pág. ${p.src}</span>
        <div class="page-actions">
          <button title="Girar 90°" data-action="rotate" aria-label="Girar página ${p.src} 90°">↻</button>
          <button class="del" title="Eliminar" data-action="delete" aria-label="Eliminar página ${p.src}">✕</button>
        </div>
      </div>`;
    grid.appendChild(card);
  });
  $('#orgCount').textContent = `${orgState.pages.length} página(s)`;
  $('#orgBar').hidden = orgState.pages.length === 0;
  $('#orgReset').hidden = !orgState.original;
}

async function openOrganize(file) {
  if (!file) {
    const files = await window.api.pickFiles({ filters: [{ name: 'PDF', extensions: ['pdf'] }] });
    if (!files.length) return;
    file = files[0];
  }
  orgState.file = file;
  orgState.original = null;
  setPreview('before', file);
  $('#orgName').textContent = pathApi.basename(file);
  $('#orgPages').innerHTML = '<div class="loading">Generando miniaturas…</div>';
  $('#orgBar').hidden = true;

  const tmp = await window.api.tempDir();
  const dir = pathApi.join(tmp, `miniaturas-${Date.now()}`);
  try {
    const r = await runCore(['pdf', 'images', '--input', file, '--outdir', dir, '--width', '240']);
    orgState.pages = r.outputs.map((thumb, i) => ({ src: i + 1, rotation: 0, thumb }));
    orgState.original = orgState.pages.map((p) => ({ ...p }));
    renderOrganize();
  } catch (err) {
    $('#orgPages').innerHTML = '';
    $('#orgName').textContent = 'Ningún PDF abierto';
    toast(`No se pudo abrir el PDF: ${err.message}`, 'error');
  }
}

$('#orgPick').addEventListener('click', () => openOrganize());
setupDrop($('#orgPages'), (files) => {
  const pdf = files.find((f) => extOf(f) === 'pdf');
  if (pdf) openOrganize(pdf);
  else toast('Suelta un archivo PDF', 'error');
});

$('#orgReset').addEventListener('click', () => {
  if (!orgState.original) return;
  orgState.pages = orgState.original.map((p) => ({ ...p }));
  renderOrganize();
});

$('#orgPages').addEventListener('click', (e) => {
  const btn = e.target.closest('[data-action]');
  if (!btn) return;
  const index = Number(btn.closest('.page-card').dataset.index);
  if (btn.dataset.action === 'rotate') {
    orgState.pages[index].rotation = (orgState.pages[index].rotation + 90) % 360;
    renderOrganize();
  } else if (btn.dataset.action === 'delete') {
    orgState.pages.splice(index, 1);
    renderOrganize();
  }
});

let dragFrom = null;
const orgGrid = $('#orgPages');
orgGrid.addEventListener('dragstart', (e) => {
  const card = e.target.closest('.page-card');
  if (!card) return;
  dragFrom = Number(card.dataset.index);
  card.classList.add('dragging');
  e.dataTransfer.effectAllowed = 'move';
});
orgGrid.addEventListener('dragend', () => {
  dragFrom = null;
  $$('.page-card', orgGrid).forEach((c) => c.classList.remove('dragging', 'drop-target'));
});
orgGrid.addEventListener('dragover', (e) => {
  e.preventDefault();
  const card = e.target.closest('.page-card');
  if (!card) return;
  $$('.page-card', orgGrid).forEach((c) => c.classList.toggle('drop-target', c === card));
});
orgGrid.addEventListener('drop', (e) => {
  e.preventDefault();
  const card = e.target.closest('.page-card');
  if (!card || dragFrom === null) return;
  const to = Number(card.dataset.index);
  const [moved] = orgState.pages.splice(dragFrom, 1);
  orgState.pages.splice(to, 0, moved);
  dragFrom = null;
  renderOrganize();
});

$('#orgSave').addEventListener('click', () =>
  withBusy($('#orgSave'), async () => {
    if (!orgState.file || !orgState.pages.length) return;
    const def = pathApi.join(pathApi.dirname(orgState.file), stemOf(orgState.file) + '_organizado.pdf');
    const out = await window.api.pickSave({ defaultPath: def, filters: [{ name: 'PDF', extensions: ['pdf'] }] });
    if (!out) return;
    const spec = orgState.pages.map((p) => `${p.src}:${p.rotation}`).join(',');
    try {
      const r = await runCore(['pdf', 'arrange', '--input', orgState.file, '--output', out, '--spec', spec]);
      setPreview('after', out);
      toast(`PDF guardado con ${r.pages} página(s)`, 'ok');
      window.api.reveal(out);
      historyRecord('organize', orgState.file, out, true, null);
    } catch (err) {
      toast(`Error al guardar: ${err.message}`, 'error');
      historyRecord('organize', orgState.file, null, false, err.message);
    }
  }),
);

/* ---------- UNIR ---------- */
const mergeState = { files: [], out: null };

function renderMergeFiles() {
  $('#mergeFiles').innerHTML = mergeState.files
    .map(
      (f, i) => `
      <div class="file-row">
        <span class="badge">pdf</span>
        <span class="fname" title="${escapeHtml(f)}">${escapeHtml(pathApi.basename(f))}</span>
        <span class="fdir">${escapeHtml(pathApi.dirname(f))}</span>
        <button class="icon-btn" data-move="up" data-index="${i}" title="Subir" ${i === 0 ? 'disabled' : ''} aria-label="Subir ${escapeHtml(pathApi.basename(f))}">↑</button>
        <button class="icon-btn" data-move="down" data-index="${i}" title="Bajar" ${i === mergeState.files.length - 1 ? 'disabled' : ''} aria-label="Bajar ${escapeHtml(pathApi.basename(f))}">↓</button>
        <button class="icon-btn" data-remove="${i}" title="Quitar" aria-label="Quitar ${escapeHtml(pathApi.basename(f))}">✕</button>
      </div>`,
    )
    .join('');
}

function addMergeFiles(files) {
  for (const f of files) {
    if (extOf(f) === 'pdf' && !mergeState.files.includes(f)) mergeState.files.push(f);
    else if (extOf(f) !== 'pdf') toast(`Se ignoró ${pathApi.basename(f)}: solo PDF`, 'error');
  }
  renderMergeFiles();
  setPreview('before', mergeState.files[0]);
}

$('#mergeFiles').addEventListener('click', (e) => {
  const move = e.target.closest('[data-move]');
  const remove = e.target.closest('[data-remove]');
  if (move) {
    const i = Number(move.dataset.index);
    const j = move.dataset.move === 'up' ? i - 1 : i + 1;
    if (j < 0 || j >= mergeState.files.length) return;
    [mergeState.files[i], mergeState.files[j]] = [mergeState.files[j], mergeState.files[i]];
    renderMergeFiles();
  } else if (remove) {
    mergeState.files.splice(Number(remove.dataset.remove), 1);
    renderMergeFiles();
  }
});

$('#mergePick').addEventListener('click', async () => {
  const files = await window.api.pickFiles({ filters: [{ name: 'PDF', extensions: ['pdf'] }] });
  addMergeFiles(files);
});
setupDrop($('#mergeDrop'), addMergeFiles);

$('#mergeOutPick').addEventListener('click', async () => {
  const def = mergeState.files.length
    ? pathApi.join(pathApi.dirname(mergeState.files[0]), 'unido.pdf')
    : 'unido.pdf';
  const out = await window.api.pickSave({ defaultPath: def, filters: [{ name: 'PDF', extensions: ['pdf'] }] });
  if (out) { mergeState.out = out; $('#mergeOut').value = out; }
});

$('#mergeRun').addEventListener('click', () =>
  withBusy($('#mergeRun'), async () => {
    if (mergeState.files.length < 1) { toast('Añade al menos un PDF', 'error'); return; }
    let out = mergeState.out;
    if (!out) {
      out = await window.api.pickSave({
        defaultPath: pathApi.join(pathApi.dirname(mergeState.files[0]), 'unido.pdf'),
        filters: [{ name: 'PDF', extensions: ['pdf'] }],
      });
      if (!out) return;
      mergeState.out = out;
      $('#mergeOut').value = out;
    }
    try {
      const r = await runCore(['pdf', 'merge', ...mergeState.files.flatMap((f) => ['--input', f]), '--output', out]);
      renderResults('#mergeResults', [{ ok: true, msg: `PDF unido con ${r.pages} página(s): ${out}`, out }]);
      toast('PDFs unidos', 'ok');
      historyRecord('merge', mergeState.files.join('; '), out, true, null);
    } catch (err) {
      renderResults('#mergeResults', [{ ok: false, msg: err.message }]);
      toast(`Error al unir: ${err.message}`, 'error');
      historyRecord('merge', mergeState.files.join('; '), null, false, err.message);
    }
  }),
);

/* ---------- DIVIDIR ---------- */
const splitState = { file: null, outdir: null };

$('#splitPick').addEventListener('click', async () => {
  const files = await window.api.pickFiles({ filters: [{ name: 'PDF', extensions: ['pdf'] }] });
  if (!files.length) return;
  splitState.file = files[0];
  $('#splitName').textContent = pathApi.basename(files[0]);
  setPreview('before', files[0]);
});

$('#splitOutdirPick').addEventListener('click', async () => {
  const dir = await window.api.pickDir();
  if (dir) { splitState.outdir = dir; $('#splitOutdir').value = dir; }
});

$('#splitRun').addEventListener('click', () =>
  withBusy($('#splitRun'), async () => {
    if (!splitState.file) { toast('Abre un PDF primero', 'error'); return; }
    const outdir = splitState.outdir || pathApi.dirname(splitState.file);
    const ranges = $('#splitRanges').value.trim() || 'each';
    try {
      const r = await runCore(['pdf', 'split', '--input', splitState.file, '--outdir', outdir, '--ranges', ranges]);
      renderResults('#splitResults', r.outputs.map((o) => ({ ok: true, msg: o, out: o })));
      toast(`${r.outputs.length} archivo(s) generado(s)`, 'ok');
      historyRecord('split', splitState.file, r.outputs.join('; '), true, null);
    } catch (err) {
      renderResults('#splitResults', [{ ok: false, msg: err.message }]);
      toast(`Error al dividir: ${err.message}`, 'error');
      historyRecord('split', splitState.file, null, false, err.message);
    }
  }),
);

/* ---------- EXTRAS PDF ---------- */
const EXTRA_TOOLS = {
  ocr: {
    desc: 'Reconoce el texto de un PDF escaneado y lo añade como capa buscable.',
    suffix: '_ocr.pdf',
    fields: [
      { key: 'pages', label: 'Páginas (ej. 1-3)', placeholder: 'Todas' },
      { key: 'lang', label: 'Idioma', type: 'select', options: ['es-MX', 'es-ES', 'en-US', 'en-GB', 'pt-BR', 'fr-FR', 'de-DE'], def: 'es-MX' },
    ],
    args: (v) => ['--lang', v.lang, ...(v.pages ? ['--pages', v.pages] : [])],
    describe: (r) => `Texto reconocido: ${r.chars} caracteres en ${r.pages} página(s) (${r.language})`,
  },
  compress: {
    desc: 'Reduce el peso del PDF: "ligera" limpia objetos; "media/fuerte" rasterizan las páginas.',
    suffix: '_comprimido.pdf',
    fields: [
      { key: 'level', label: 'Nivel', type: 'select', options: [['light', 'Ligera'], ['medium', 'Media'], ['strong', 'Fuerte']], def: 'medium' },
      { key: 'dpi', label: 'DPI de las imágenes', type: 'number', def: 150 },
      { key: 'quality', label: 'Calidad JPEG', type: 'number', def: 75 },
    ],
    args: (v) => ['--level', v.level, '--dpi', v.dpi, '--quality', v.quality],
    describe: (r) => `Tamaño: ${fmtSize(r.before)} → ${fmtSize(r.after)}`,
  },
  watermark: {
    desc: 'Escribe un texto en diagonal sobre las páginas.',
    suffix: '_marca.pdf',
    fields: [
      { key: 'text', label: 'Texto', def: 'CONFIDENCIAL' },
      { key: 'opacity', label: 'Opacidad (0-1)', type: 'number', def: 0.25, step: 0.05 },
      { key: 'angle', label: 'Ángulo', type: 'number', def: 45 },
      { key: 'size', label: 'Tamaño de letra', type: 'number', def: 48 },
      { key: 'color', label: 'Color', type: 'color', def: '#666666' },
      { key: 'pages', label: 'Páginas', placeholder: 'Todas' },
    ],
    args: (v) => ['--text', v.text, '--opacity', v.opacity, '--angle', v.angle, '--size', v.size, '--color', v.color, ...(v.pages ? ['--pages', v.pages] : [])],
    describe: (r) => `Marca aplicada en ${r.pages} página(s)`,
  },
  stamp: {
    desc: 'Inserta una imagen (firma, sello o logo) en el PDF.',
    suffix: '_firmado.pdf',
    fields: [
      { key: 'image', label: 'Imagen (PNG/JPG)', type: 'file', required: true },
      { key: 'pages', label: 'Páginas', placeholder: 'Todas' },
      { key: 'x', label: 'Posición X (0-1)', type: 'number', def: 0.6, step: 0.05 },
      { key: 'y', label: 'Posición Y (0-1)', type: 'number', def: 0.08, step: 0.05 },
      { key: 'width', label: 'Ancho (0-1)', type: 'number', def: 0.25, step: 0.05 },
      { key: 'opacity', label: 'Opacidad', type: 'number', def: 1, step: 0.1 },
    ],
    args: (v) => ['--image', v.image, '--x', v.x, '--y', v.y, '--width', v.width, '--opacity', v.opacity, ...(v.pages ? ['--pages', v.pages] : [])],
    describe: (r) => `Imagen insertada en ${r.pages} página(s)`,
  },
  protect: {
    desc: 'Cifra el PDF con contraseña (RC4 128 bits).',
    suffix: '_protegido.pdf',
    fields: [
      { key: 'userpass', label: 'Contraseña de apertura', type: 'password' },
      { key: 'ownerpass', label: 'Contraseña de propietario (opcional)', type: 'password' },
      { key: 'noprint', label: 'Bloquear impresión', type: 'check' },
      { key: 'nocopy', label: 'Bloquear copia', type: 'check' },
      { key: 'nomodify', label: 'Bloquear edición', type: 'check' },
    ],
    args: (v) => ['--user-pass', v.userpass || '', '--owner-pass', v.ownerpass || '', ...(v.noprint ? ['--no-print'] : []), ...(v.nocopy ? ['--no-copy'] : []), ...(v.nomodify ? ['--no-modify'] : [])],
    describe: () => 'PDF protegido con contraseña',
  },
  unprotect: {
    desc: 'Quita la contraseña de un PDF (necesitas conocerla).',
    suffix: '_liberado.pdf',
    fields: [{ key: 'password', label: 'Contraseña actual', type: 'password' }],
    args: (v) => ['--password', v.password || ''],
    describe: () => 'Contraseña eliminada',
  },
};

const extraState = { tool: 'ocr', input: null };

function fmtSize(bytes) {
  if (bytes == null) return '?';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(2)} MB`;
}

function suggestedExtraOutput() {
  if (!extraState.input) return '';
  return pathApi.join(pathApi.dirname(extraState.input), stemOf(extraState.input) + EXTRA_TOOLS[extraState.tool].suffix);
}

function renderExtraFields() {
  const tool = EXTRA_TOOLS[extraState.tool];
  $('#extraDesc').textContent = tool.desc;
  $('#extraOptions').innerHTML = tool.fields
    .map((f) => {
      const id = 'x-' + f.key;
      if (f.type === 'select') {
        const opts = f.options
          .map((o) => (Array.isArray(o) ? `<option value="${o[0]}" ${o[0] === f.def ? 'selected' : ''}>${o[1]}</option>` : `<option ${o === f.def ? 'selected' : ''}>${o}</option>`))
          .join('');
        return `<label class="field">${f.label}<select id="${id}">${opts}</select></label>`;
      }
      if (f.type === 'check') return `<label class="field check"><input type="checkbox" id="${id}" /> ${f.label}</label>`;
      if (f.type === 'file') {
        return `<label class="field">${f.label}<div class="row"><input id="${id}" readonly placeholder="Elige una imagen" /><button class="btn small" data-file="${id}">Elegir</button></div></label>`;
      }
      const val = f.def !== undefined ? ` value="${f.def}"` : '';
      const step = f.step ? ` step="${f.step}"` : '';
      return `<label class="field">${f.label}<input id="${id}" type="${f.type || 'text'}"${val}${step} placeholder="${f.placeholder || ''}" /></label>`;
    })
    .join('');
  $('#extraOutput').value = suggestedExtraOutput();
}

function collectExtra() {
  const values = {};
  for (const f of EXTRA_TOOLS[extraState.tool].fields) {
    const el = document.getElementById('x-' + f.key);
    if (!el) continue;
    values[f.key] = f.type === 'check' ? el.checked : el.value;
  }
  return values;
}

$$('#extraTabs .tool-tab').forEach((tab) =>
  tab.addEventListener('click', () => {
    $$('#extraTabs .tool-tab').forEach((t) => t.classList.toggle('active', t === tab));
    extraState.tool = tab.dataset.extra;
    renderExtraFields();
  }),
);

$('#extraInputPick').addEventListener('click', async () => {
  const files = await window.api.pickFiles({ filters: [{ name: 'PDF', extensions: ['pdf'] }] });
  if (!files.length) return;
  extraState.input = files[0];
  $('#extraInput').value = files[0];
  $('#extraOutput').value = suggestedExtraOutput();
  setPreview('before', files[0]);
});

$('#extraOutputPick').addEventListener('click', async () => {
  const out = await window.api.pickSave({
    defaultPath: $('#extraOutput').value || suggestedExtraOutput(),
    filters: [{ name: 'PDF', extensions: ['pdf'] }],
  });
  if (out) $('#extraOutput').value = out;
});

$('#extraOptions').addEventListener('click', async (e) => {
  const btn = e.target.closest('[data-file]');
  if (!btn) return;
  const files = await window.api.pickFiles({ filters: [{ name: 'Imágenes', extensions: IMAGE_EXTS }] });
  if (files.length) document.getElementById(btn.dataset.file).value = files[0];
});

$('#extraRun').addEventListener('click', async () => {
  const btn = $('#extraRun');
  const progress = $('#extraProgress');
  const isSlow = extraState.tool === 'ocr' || extraState.tool === 'compress';
  setButtonLoading(btn, true);
  if (isSlow) { progress.hidden = false; progress.classList.add('show'); }
  try {
    if (!extraState.input) { toast('Elige un PDF de entrada', 'error'); return; }
    const tool = EXTRA_TOOLS[extraState.tool];
    const values = collectExtra();
    const missing = tool.fields.find((f) => f.required && !values[f.key]);
    if (missing) { toast(`Falta: ${missing.label}`, 'error'); return; }

    let out = $('#extraOutput').value || suggestedExtraOutput();
    if (!out) {
      out = await window.api.pickSave({ filters: [{ name: 'PDF', extensions: ['pdf'] }] });
      if (!out) return;
      $('#extraOutput').value = out;
    }
    try {
      const res = await runCore(['pdf', extraState.tool, '--input', extraState.input, '--output', out, ...tool.args(values)]);
      renderResults('#extraResults', [{ ok: true, msg: `${tool.describe(res)} → ${out}`, out }]);
      setPreview('after', out);
      toast('Listo', 'ok');
      historyRecord(extraState.tool, extraState.input, out, true, null);
    } catch (err) {
      renderResults('#extraResults', [{ ok: false, msg: err.message }]);
      toast(`Error: ${err.message}`, 'error');
      historyRecord(extraState.tool, extraState.input, null, false, err.message);
    }
  } finally {
    setButtonLoading(btn, false);
    progress.hidden = true;
    progress.classList.remove('show');
  }
});

renderExtraFields();

/* ---------- PDF → OFFICE ---------- */
const poState = { file: null };
$('#poPick').addEventListener('click', async () => {
  const files = await window.api.pickFiles({ filters: [{ name: 'PDF', extensions: ['pdf'] }] });
  if (!files.length) return;
  poState.file = files[0];
  $('#poInput').value = files[0];
  setPreview('before', files[0]);
});

async function convertToOffice(kind) {
  if (!poState.file) { toast('Elige un PDF de entrada', 'error'); return; }
  const isWord = kind === 'word';
  const ext = isWord ? 'docx' : 'xlsx';
  const out = await window.api.pickSave({
    defaultPath: pathApi.join(pathApi.dirname(poState.file), stemOf(poState.file) + '.' + ext),
    filters: isWord
      ? [{ name: 'Word', extensions: ['docx'] }]
      : [{ name: 'Excel', extensions: ['xlsx'] }, { name: 'CSV', extensions: ['csv'] }],
  });
  if (!out) return;

  const args = ['pdf', isWord ? 'to-word' : 'to-excel', '--input', poState.file, '--output', out];
  if (!isWord) args.push('--pages', $('#poPages').value.trim() || 'all');
  if ($('#poOcr').checked) args.push('--ocr');
  args.push('--math', $('#poMath').value);

  const btn = isWord ? $('#poWord') : $('#poExcel');
  await withBusy(btn, async () => {
    try {
      const res = await runCore(args);
      const extra = isWord ? '' : ` (${res.rows} fila(s), ${res.columns} columna(s))`;
      renderResults('#poResults', [{ ok: true, msg: `${res.output}${extra}`, out: res.output }]);
      setPreview('after', res.output);
      toast('Conversión terminada', 'ok');
      historyRecord(isWord ? 'to-word' : 'to-excel', poState.file, res.output, true, null);
    } catch (err) {
      renderResults('#poResults', [{ ok: false, msg: err.message }]);
      toast(`Error: ${err.message}`, 'error');
      historyRecord(isWord ? 'to-word' : 'to-excel', poState.file, null, false, err.message);
    }
  });
}

$('#poWord').addEventListener('click', () => convertToOffice('word'));
$('#poExcel').addEventListener('click', () => convertToOffice('excel'));
(async function init() {
  const status = $('#coreStatus');
  try {
    const info = await window.api.info();
    if (!info.coreExists) {
      status.textContent = 'Núcleo no encontrado';
      status.classList.add('err');
      return;
    }
    const res = await window.api.runCore(['ping']);
    if (res && res.ok) {
      status.textContent = `Núcleo v${res.result.version} listo`;
      status.classList.add('ok');
    } else {
      status.textContent = 'Error al iniciar el núcleo';
      status.classList.add('err');
    }
  } catch {
    status.textContent = 'Error al iniciar el núcleo';
    status.classList.add('err');
  }
})();

/* ---------- Historial: inicialización y listeners ---------- */
(async () => {
  await historyLoad();
  $('#historyRefresh')?.addEventListener('click', () => historyLoad());
  $('#historyClear')?.addEventListener('click', () => historyClear());
})();

/* ---------- VISTA PREVIA (antes / después) ---------- */
const previewState = { before: null, after: null };
const previewTokens = { before: 0, after: 0 };
const previewCache = new Map();
const PREVIEW_ICONS = { docx: '📄', xlsx: '📊', csv: '📊', txt: '📝', pdf: '📕' };

function setPreview(side, file) {
  previewState[side] = file || null;
  renderPreview(side);
}

async function renderPreview(side) {
  const el = side === 'before' ? $('#previewBefore') : $('#previewAfter');
  const file = previewState[side];
  const token = ++previewTokens[side];
  if (!file) {
    el.innerHTML = `<div class="preview-empty">${side === 'before' ? 'Sin archivo' : 'Sin resultado'}</div>`;
    return;
  }
  const ext = extOf(file);
  const name = escapeHtml(pathApi.basename(file));
  const stat = await window.api.stat(file);
  if (token !== previewTokens[side]) return;
  const meta = [ext.toUpperCase() || 'Archivo', stat ? fmtSize(stat.size) : ''].filter(Boolean).join(' · ');

  if (isImage(ext)) {
    el.innerHTML = `<div class="preview-media"><img src="${fileUrl(file)}" alt="" /></div>
      <div class="preview-caption"><strong title="${name}">${name}</strong><span>${meta}</span></div>`;
    return;
  }

  if (ext === 'pdf') {
    el.innerHTML = `<div class="preview-media preview-loading">Generando vista previa…</div>
      <div class="preview-caption"><strong title="${name}">${name}</strong><span>${meta}</span></div>`;
    try {
      const info = await runCore(['pdf', 'info', '--input', file]);
      let thumb = previewCache.get(file);
      if (!thumb) {
        const tmp = await window.api.tempDir();
        const dir = pathApi.join(tmp, 'preview', `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`);
        const r = await runCore(['pdf', 'images', '--input', file, '--outdir', dir, '--pages', '1', '--width', '520']);
        thumb = r.outputs[0];
        previewCache.set(file, thumb);
      }
      if (token !== previewTokens[side]) return;
      el.innerHTML = `<div class="preview-media"><img src="${fileUrl(thumb)}" alt="" /></div>
        <div class="preview-caption"><strong title="${name}">${name}</strong><span>PDF · ${info.pages} página(s)${stat ? ' · ' + fmtSize(stat.size) : ''}</span></div>`;
    } catch (err) {
      if (token !== previewTokens[side]) return;
      el.innerHTML = `<div class="preview-empty">No se pudo previsualizar:<br />${escapeHtml(err.message)}</div>
        <div class="preview-caption"><strong title="${name}">${name}</strong><span>${meta}</span></div>`;
    }
    return;
  }

  el.innerHTML = `<div class="preview-icon">${PREVIEW_ICONS[ext] || '📁'}</div>
    <div class="preview-caption"><strong title="${name}">${name}</strong><span>${meta}</span></div>`;
}
