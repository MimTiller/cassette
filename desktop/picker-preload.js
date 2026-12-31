const { contextBridge, ipcRenderer } = require('electron');
contextBridge.exposeInMainWorld('picker', {
  onSources: (hear) => ipcRenderer.once('sources', (_event, sources) => hear(sources)),
  pick: (id) => ipcRenderer.send('picked', id),
});
