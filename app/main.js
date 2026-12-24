const { app, BrowserWindow, Menu, ipcMain, dialog, shell } = require('electron');
const path = require('path');
const os = require('os');
const fs = require('fs');
const { execFile } = require('child_process');

let win = null;

function corePath() {
  if (app.isPackaged) {
    return path.join(process.resourcesPath, 'core', 'fileforge-core.exe');
  }
  return path.join(__dirname, '..', 'core', 'target', 'release', 'fileforge-core.exe');
}

function runCore(args) {
  return new Promise((resolve) => {
    const exe = corePath();
    if (!fs.existsSync(exe)) {
      resolve({ ok: false, error: `No se encontró el núcleo FileForge en ${exe}` });
      return;
    }
    execFile(
      exe,
      args.map(String),
      { windowsHide: true, maxBuffer: 256 * 1024 * 1024 },
      (err, stdout, stderr) => {
        const text = (stdout || '').trim();
        const lines = text.split(/\r?\n/).filter(Boolean);
        const last = lines[lines.length - 1] || '';
        try {
          resolve(JSON.parse(last));
        } catch {
          resolve({
            ok: false,
            error: (stderr || text || String(err)).trim() || 'El núcleo no devolvió una respuesta válida',
          });
        }
      },
    );
  });
}

function createMenu() {
  const template = [
    {
      label: 'Archivo',
      submenu: [{ role: 'quit', label: 'Salir' }],
    },
    {
      label: 'Editar',
      submenu: [
        { role: 'undo', label: 'Deshacer' },
        { role: 'redo', label: 'Rehacer' },
        { type: 'separator' },
        { role: 'cut', label: 'Cortar' },
        { role: 'copy', label: 'Copiar' },
        { role: 'paste', label: 'Pegar' },
        { role: 'selectAll', label: 'Seleccionar todo' },
      ],
    },
    {
      label: 'Ver',
      submenu: [
        { role: 'reload', label: 'Recargar' },
        { role: 'toggleDevTools', label: 'Herramientas de desarrollo' },
        { type: 'separator' },
        { role: 'resetZoom', label: 'Zoom normal' },
        { role: 'zoomIn', label: 'Acercar' },
        { role: 'zoomOut', label: 'Alejar' },
        { role: 'togglefullscreen', label: 'Pantalla completa' },
      ],
    },
  ];
  Menu.setApplicationMenu(Menu.buildFromTemplate(template));
}

function createWindow() {
  win = new BrowserWindow({
    width: 1280,
    height: 820,
    minWidth: 980,
    minHeight: 640,
    backgroundColor: '#0e1016',
    title: 'FileForge',
    show: false,
    webPreferences: {
      preload: path.join(__dirname, 'preload.js'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: false,
    },
  });
  win.loadFile(path.join(__dirname, 'renderer', 'index.html'));
  win.once('ready-to-show', () => win.show());
}

function registerIpc() {
  ipcMain.handle('core:run', (_event, args) => runCore(args));

  ipcMain.handle('dialog:files', async (_event, opts = {}) => {
    const properties = ['openFile'];
    if (opts.multi !== false) properties.push('multiSelections');
    const res = await dialog.showOpenDialog(win, {
      properties,
      filters: opts.filters || [],
      title: opts.title || 'Elegir archivos',
    });
    return res.canceled ? [] : res.filePaths;
  });

  ipcMain.handle('dialog:save', async (_event, opts = {}) => {
    const res = await dialog.showSaveDialog(win, {
      defaultPath: opts.defaultPath,
      filters: opts.filters || [],
      title: opts.title || 'Guardar como',
    });
    return res.canceled ? null : res.filePath;
  });

  ipcMain.handle('dialog:dir', async () => {
    const res = await dialog.showOpenDialog(win, {
      properties: ['openDirectory', 'createDirectory'],
      title: 'Elegir carpeta',
    });
    return res.canceled ? null : res.filePaths[0];
  });

  ipcMain.handle('app:temp', () => path.join(os.tmpdir(), 'fileforge'));
  ipcMain.handle('file:stat', (_event, p) => {
    try {
      const st = fs.statSync(p);
      return { size: st.size, mtime: st.mtimeMs, isFile: st.isFile() };
    } catch {
      return null;
    }
  });
  ipcMain.handle('shell:open', (_event, p) => shell.openPath(p));
  ipcMain.handle('shell:reveal', (_event, p) => shell.showItemInFolder(p));
  ipcMain.handle('app:info', () => ({
    core: corePath(),
    coreExists: fs.existsSync(corePath()),
    versions: process.versions,
  }));

  /* ---------- Historial de operaciones ---------- */
  const HISTORY_FILE = path.join(os.tmpdir(), 'fileforge', 'history.json');

  function readHistory() {
    try {
      if (!fs.existsSync(HISTORY_FILE)) return [];
      const raw = fs.readFileSync(HISTORY_FILE, 'utf8');
      const arr = JSON.parse(raw);
      return Array.isArray(arr) ? arr : [];
    } catch {
      return [];
    }
  }

  function writeHistory(arr) {
    try {
      fs.mkdirSync(path.dirname(HISTORY_FILE), { recursive: true });
      fs.writeFileSync(HISTORY_FILE, JSON.stringify(arr.slice(-100), null, 2), 'utf8');
    } catch {
      // silencioso: no bloquear la app por fallo de historial
    }
  }

  ipcMain.handle('history:list', () => readHistory());

  ipcMain.handle('history:add', (_event, entry) => {
    const arr = readHistory();
    arr.unshift({
      id: Date.now().toString(36) + Math.random().toString(36).slice(2, 7),
      ts: Date.now(),
      ...entry,
    });
    writeHistory(arr);
    return arr[0];
  });

  ipcMain.handle('history:clear', () => {
    writeHistory([]);
    return { ok: true };
  });
}

app.whenReady().then(() => {
  registerIpc();
  createMenu();
  createWindow();
  app.on('activate', () => {
    if (BrowserWindow.getAllWindows().length === 0) createWindow();
  });
});

app.on('window-all-closed', () => app.quit());
