const { contextBridge, ipcRenderer, webUtils } = require('electron');
const path = require('path');

contextBridge.exposeInMainWorld('api', {
  runCore: (args) => ipcRenderer.invoke('core:run', args),
  pickFiles: (opts) => ipcRenderer.invoke('dialog:files', opts),
  pickSave: (opts) => ipcRenderer.invoke('dialog:save', opts),
  pickDir: () => ipcRenderer.invoke('dialog:dir'),
  tempDir: () => ipcRenderer.invoke('app:temp'),
  stat: (p) => ipcRenderer.invoke('file:stat', p),
  openPath: (p) => ipcRenderer.invoke('shell:open', p),
  reveal: (p) => ipcRenderer.invoke('shell:reveal', p),
  info: () => ipcRenderer.invoke('app:info'),
  history: {
    list: () => ipcRenderer.invoke('history:list'),
    add: (entry) => ipcRenderer.invoke('history:add', entry),
    clear: () => ipcRenderer.invoke('history:clear'),
  },
  getPathForFile: (file) => webUtils.getPathForFile(file),
  path: {
    join: (...parts) => path.join(...parts),
    dirname: (p) => path.dirname(p),
    basename: (p) => path.basename(p),
    extname: (p) => path.extname(p),
    parse: (p) => path.parse(p),
  },
});
