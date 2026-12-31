// RWND for Windows and Linux: the web app in a window of its own. What is on rwnd.chat is what it shows, so a release of the
// site is one of this app too; the app itself changes seldom, and then updates itself (see `updates`).
const { app, BrowserWindow, Menu, Tray, Notification, desktopCapturer, ipcMain, nativeImage, session, shell } = require('electron');
const fs = require('node:fs');
const path = require('node:path');
const sound = require('./sound.js');

const HOME = process.env.RWND_URL || 'https://rwnd.chat/';
const ORIGIN = new URL(HOME).origin;
const icon = path.join(__dirname, 'build', 'icon.png');
// What the page may be given. Everything else is refused, and so is any other page.
const ALLOWED = new Set(['media', 'display-capture', 'notifications', 'fullscreen', 'clipboard-sanitized-write', 'clipboard-read', 'speaker-selection', 'keyboardLock']);
const CHECK_EVERY_MS = 4 * 60 * 60 * 1000;

let win = null;
let tray = null;
let quitting = false;
let updateReady = null;
// What the share being started is to have for sound, and what ends the sound of the one that runs.
let soundWanted = null;
let soundEnd = null;

const ours = (url) => { try { return new URL(url).origin === ORIGIN; } catch { return false; } };
const outside = (url) => { if (/^(https?|mailto):/i.test(url)) shell.openExternal(url); };

// Where the window was, for the next start.
const placeFile = () => path.join(app.getPath('userData'), 'window.json');
function place() {
  try { return JSON.parse(fs.readFileSync(placeFile(), 'utf8')); } catch { return {}; }
}
function keepPlace() {
  if (!win || win.isDestroyed()) return;
  try { fs.writeFileSync(placeFile(), JSON.stringify({ ...win.getNormalBounds(), maximized: win.isMaximized() })); } catch { /* only a convenience */ }
}

function show() {
  if (!win) return;
  if (win.isMinimized()) win.restore();
  win.show();
  win.focus();
}

function open() {
  const { maximized, ...bounds } = place();
  win = new BrowserWindow({
    width: 1280, height: 800, ...bounds, minWidth: 380, minHeight: 480,
    title: 'RWND', icon, backgroundColor: '#1e1f22', autoHideMenuBar: true,
    webPreferences: {
      contextIsolation: true, sandbox: true, nodeIntegration: false,
      preload: path.join(__dirname, 'preload.js'),
      // A call goes on while the window is hidden or behind another.
      backgroundThrottling: false,
      spellcheck: true,
    },
  });
  if (maximized) win.maximize();
  const page = win.webContents;
  page.setWindowOpenHandler(({ url }) => { outside(url); return { action: 'deny' }; });
  page.on('will-navigate', (event, url) => { if (!ours(url)) { event.preventDefault(); outside(url); } });
  page.on('did-fail-load', (_event, code, _why, _url, main) => {
    // -3: another load took its place.
    if (main && code !== -3) win.loadFile(path.join(__dirname, 'offline.html'), { query: { home: HOME } });
  });
  page.on('context-menu', (_event, at) => {
    const items = at.misspelledWord ? at.dictionarySuggestions.map((word) => ({ label: word, click: () => page.replaceMisspelling(word) })) : [];
    if (at.isEditable) items.push({ role: 'cut' }, { role: 'copy' }, { role: 'paste' });
    else if (at.selectionText) items.push({ role: 'copy' });
    if (items.length) Menu.buildFromTemplate(items).popup({ window: win });
  });
  // Closing leaves it in the tray, where messages and calls go on.
  win.on('close', (event) => {
    keepPlace();
    if (!quitting && tray) { event.preventDefault(); win.hide(); }
  });
  win.on('closed', () => { win = null; });
  win.loadURL(HOME);
}

function trayMenu() {
  return Menu.buildFromTemplate([
    { label: 'Open RWND', click: show },
    ...(updateReady ? [{ label: `Restart to update to ${updateReady}`, click: restartToUpdate }] : []),
    { type: 'separator' },
    { label: `Version ${app.getVersion()}`, enabled: false },
    { label: 'Quit', click: () => { quitting = true; app.quit(); } },
  ]);
}

// This app's own processes, whose sound is the call.
const own = () => new Set([process.pid, ...app.getAppMetrics().map((m) => m.pid)]);

// "Share your screen": the page asks for a screen or a window, and the choice is made here, of its sound too. Under Wayland the
// system asks itself, and what it gives is the only one there is.
function shareScreen() {
  session.defaultSession.setDisplayMediaRequestHandler(async (request, answer) => {
    soundWanted = null;
    if (!ours(request.securityOrigin)) return answer({});
    let sources = [];
    try {
      sources = await desktopCapturer.getSources({ types: ['screen', 'window'], thumbnailSize: { width: 320, height: 180 }, fetchWindowIcons: false });
    } catch { /* refused by the system */ }
    const picked = await pick(sources);
    if (!picked) return answer({});
    soundWanted = picked.sound;
    return answer({ video: picked.source });
  });

  const end = () => { if (soundEnd) soundEnd(); soundEnd = null; };
  const fromUs = (event) => win && event.sender === win.webContents && ours(event.senderFrame ? event.senderFrame.url : '');
  ipcMain.handle('sound:start', (event) => {
    end();
    if (!fromUs(event) || !soundWanted) return false;
    const page = event.sender;
    let over = false;
    soundEnd = sound.start(soundWanted, own, (pcm) => { if (!over && !page.isDestroyed()) page.send('sound', pcm); }, () => { over = true; });
    soundWanted = null;
    return !!soundEnd;
  });
  ipcMain.on('sound:stop', (event) => { if (fromUs(event)) end(); });
  app.on('web-contents-created', (_event, page) => page.on('did-start-navigation', (at) => { if (at.isMainFrame && !at.isSameDocument && win && page === win.webContents) end(); }));
  app.on('will-quit', end);
}

async function pick(sources) {
  if (!sources.length || !win) return null;
  const can = await sound.possible();
  const apps = can ? await sound.choices(own()) : [];
  const windows = process.platform === 'win32';
  const things = sources.map((s) => ({
    id: s.id, name: s.name, screen: s.id.startsWith('screen:'), picture: s.thumbnail.toDataURL(),
    // The sound a window comes with: its program's, which Windows tells by the window and Linux by a name that fits.
    sound: s.id.startsWith('screen:') ? 'all' : windows ? `window:${s.id.split(':')[1]}` : fitting(s.name, apps),
  }));
  return new Promise((done) => {
    const picker = new BrowserWindow({
      parent: win, modal: true, width: 780, height: 620, title: 'Share your screen', icon, backgroundColor: '#2b2d31',
      autoHideMenuBar: true, minimizable: false, maximizable: false,
      webPreferences: { contextIsolation: true, sandbox: true, preload: path.join(__dirname, 'picker-preload.js') },
    });
    let picked = null;
    const heard = (event, id, wanted) => {
      if (event.sender !== picker.webContents) return;
      const source = sources.find((s) => s.id === id);
      const known = wanted === 'all' || things.some((t) => t.sound === wanted) || apps.some((a) => `app:${a.id}` === wanted);
      picked = source ? { source, sound: can && known ? wanted : null } : null;
      picker.close();
    };
    ipcMain.on('picked', heard);
    picker.on('closed', () => { ipcMain.removeListener('picked', heard); done(picked); });
    picker.webContents.on('did-finish-load', () => picker.webContents.send('sources', { things, apps, can, windows }));
    picker.loadFile(path.join(__dirname, 'picker.html'));
  });
}

// The program of `apps` whose name is in a window's title, or else everything.
function fitting(title, apps) {
  const is = title.toLowerCase();
  const one = apps.find((a) => is.includes(a.name.toLowerCase()) || is.includes(String(a.id).toLowerCase()));
  return one ? `app:${one.id}` : 'all';
}

function permissions() {
  const s = session.defaultSession;
  s.setPermissionRequestHandler((page, what, answer, details) => answer(ALLOWED.has(what) && ours(details.requestingUrl || page.getURL())));
  s.setPermissionCheckHandler((_page, what, origin) => ALLOWED.has(what) && ours(origin));
}

// New versions come from the GitHub releases of the repository. One is fetched as soon as it is there and put in place when
// the app is quit, or at once from the tray menu. Never by itself: somebody may be in a call.
function restartToUpdate() {
  quitting = true;
  require('electron-updater').autoUpdater.quitAndInstall();
}
function updates() {
  if (!app.isPackaged) return;
  const { autoUpdater } = require('electron-updater');
  autoUpdater.autoDownload = true;
  autoUpdater.autoInstallOnAppQuit = true;
  autoUpdater.on('error', (why) => console.error('[update]', why == null ? 'unknown' : why.message));
  autoUpdater.on('update-downloaded', ({ version }) => {
    if (updateReady === version) return;
    updateReady = version;
    if (tray) tray.setContextMenu(trayMenu());
    if (Notification.isSupported()) {
      const note = new Notification({ title: 'RWND has an update', body: `Version ${version} is ready. Click to restart, or it is there the next time you start RWND.`, icon });
      note.on('click', restartToUpdate);
      note.show();
    }
  });
  const check = () => autoUpdater.checkForUpdates().catch(() => { /* said by 'error' */ });
  check();
  setInterval(check, CHECK_EVERY_MS);
}

app.setAppUserModelId('chat.rwnd.desktop');
// Sound may start without a click, as when a call is answered from a notification.
app.commandLine.appendSwitch('autoplay-policy', 'no-user-gesture-required');

if (!app.requestSingleInstanceLock()) {
  app.quit();
} else {
  app.on('second-instance', show);
  app.on('before-quit', () => { quitting = true; });
  app.on('window-all-closed', () => app.quit());
  app.on('activate', () => (win ? show() : open()));
  app.whenReady().then(() => {
    Menu.setApplicationMenu(Menu.buildFromTemplate([
      { label: 'RWND', submenu: [{ role: 'reload' }, { role: 'togglefullscreen' }, { role: 'zoomIn' }, { role: 'zoomOut' }, { role: 'resetZoom' }, { role: 'toggleDevTools' }, { type: 'separator' }, { label: 'Quit', accelerator: 'CmdOrCtrl+Q', click: () => { quitting = true; app.quit(); } }] },
      { role: 'editMenu' },
    ]));
    permissions();
    shareScreen();
    try {
      tray = new Tray(nativeImage.createFromPath(icon).resize({ width: 24, height: 24 }));
      tray.setToolTip('RWND');
      tray.setContextMenu(trayMenu());
      tray.on('click', show);
    } catch { tray = null; }
    open();
    updates();
  });
}
