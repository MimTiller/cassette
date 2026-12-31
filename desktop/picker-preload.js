const { contextBridge, ipcRenderer } = require('electron');
contextBridge.exposeInMainWorld('picker', {
  onSources: (hear) => ipcRenderer.once('sources', (_event, all) => hear(all)),
  pick: (id, sound) => ipcRenderer.send('picked', id, sound),
});
