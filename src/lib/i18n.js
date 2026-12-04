// Tiny i18n: Hungarian + English. `t('key', {n: 3})` with {placeholders}.
const en = {
  library: 'Library', settings: 'Settings', clips: 'Clips', screenshots: 'Screenshots', all: 'All', favorites: 'Favorites',
  search: 'Search clips…', allGames: 'All games', sortNewest: 'Newest', sortOldest: 'Oldest', sortLargest: 'Largest', sortLongest: 'Longest',
  openFolder: 'Open folder', saveClip: 'Save clip', screenshot: 'Screenshot',
  recording: 'Recording', recordingOff: 'Recording paused', starting: 'Starting…', error: 'Error',
  lastSeconds: 'Last {t}', pause: 'Pause', resume: 'Resume', gameTracked: 'Game window recorded in the background',
  today: 'Today', yesterday: 'Yesterday', thisWeek: 'This week', earlier: 'Earlier',
  emptyTitle: 'No clips yet', emptyText: 'Press {clip} in a game to save the last {t}, or {shot} for a screenshot.',
  noResults: 'Nothing matches your search.',
  rename: 'Rename', favorite: 'Favorite', unfavorite: 'Remove favorite', copy: 'Copy', copied: 'Copied to clipboard',
  showInFolder: 'Show in folder', delete: 'Delete', open: 'Open', selected: '{n} selected', selectAll: 'Select all', clear: 'Clear',
  deleteConfirm: 'Move {n} item(s) to the Recycle Bin?', cancel: 'Cancel', deleted: 'Moved to the Recycle Bin',
  back: 'Back', edit: 'Edit', trim: 'Trim', export: 'Export', exporting: 'Exporting… {p}%', exported: 'Saved',
  mode: 'Mode', fast: 'Fast', precise: 'Precise', fastHint: 'Instant, no quality loss, cuts on the nearest second.',
  preciseHint: 'Frame-accurate, re-encoded on your GPU.', resolution: 'Resolution', original: 'Original',
  size: 'File size', noLimit: 'No limit', discord: 'Discord', audio: 'Audio', allTracks: 'All tracks', mixOnly: 'Mix only', mute: 'Muted',
  fps: 'Frame rate', saveAsNew: 'Save as new clip', replaceOriginal: 'Replace original', title: 'Title',
  duration: 'Duration', start: 'Start', end: 'End', setIn: 'Set start (I)', setOut: 'Set end (O)', resetTrim: 'Reset',
  speed: 'Speed', fullscreen: 'Fullscreen', zoomFit: 'Fit', zoom100: '100%',
  // settings
  sGeneral: 'General', sRecording: 'Recording', sAudio: 'Audio', sHotkeys: 'Hotkeys', sScreenshots: 'Screenshots',
  sStorage: 'Storage', sAppearance: 'Appearance', sNotifications: 'Notifications', sAbout: 'Updates & About',
  autostart: 'Start with Windows', autostartHint: 'Reverse runs quietly in the tray and is always ready to clip.',
  startMinimized: 'Start minimized to tray', closeToTray: 'Closing the window keeps Reverse running in the tray',
  closeToTrayHint: 'The window is fully unloaded, so Reverse uses only a few MB in the background.',
  language: 'Language', langAuto: 'System', highPriority: 'High priority capture', highPriorityHint: 'Keeps recording smooth while games use 100% of your GPU.',
  bufferEnabled: 'Replay buffer', bufferEnabledHint: 'Continuously records in the background so you can save what just happened.',
  clipClipboard: 'Copy new clips to clipboard', clipClipboardHint: 'Paste a fresh clip straight into Discord with Ctrl+V',
  clipLength: 'Clip length', clipLengthHint: 'How much is saved when you press the clip hotkey (up to 30 minutes).',
  captureTarget: 'What to capture', targetAsk: 'Ask every time', targetGame: 'Game window', targetScreen: 'Full screen',
  targetHint: 'When asking, a small box appears in-game: press the hotkey again to switch, or just wait.',
  askTimeout: 'Picker auto-confirm', monitor: 'Display', fpsLabel: 'FPS', encoder: 'Encoder', encoderAuto: 'Automatic',
  unavailable: 'not available', bitrate: 'Bitrate', bitrateHint: 'Higher = sharper video and bigger files.',
  rateControl: 'Rate control', cbr: 'Constant (CBR)', vbr: 'Variable (VBR)', preset: 'Encoder preset',
  performance: 'Performance', balanced: 'Balanced', quality: 'Quality', captureCursor: 'Record mouse cursor',
  constantFps: 'Constant frame rate', constantFpsHint: 'Best for video editors. Off = slightly smaller files.',
  bufferDisk: 'Buffer uses about {s} of disk space', native: 'Native',
  systemAudio: 'Game & system audio', microphone: 'Microphone', device: 'Device', defaultDevice: 'Default device', volume: 'Volume',
  separateTracks: 'Separate audio tracks', separateTracksHint: 'Adds the system and microphone as extra tracks (great for editing).',
  audioBitrate: 'Audio quality',
  hotkeyClip: 'Save clip', hotkeyShot: 'Take screenshot', hotkeyHint: 'Click and press a key combination. Esc to cancel.',
  pressKeys: 'Press keys…', hotkeyTaken: 'This hotkey is used by another app.', notSet: 'Not set',
  shotFormat: 'Format', shotQuality: 'JPG quality', shotClipboard: 'Copy screenshots to clipboard',
  libraryFolder: 'Library folder', bufferFolder: 'Replay buffer folder', bufferFolderHint: 'An SSD is recommended. Leave default unless you need to move it.',
  change: 'Change', reset: 'Reset', storageLimit: 'Library size limit', storageLimitHint: 'When full, the oldest non-favorite clips are deleted automatically.',
  unlimited: 'Unlimited', used: '{u} used', free: '{f} free', items: '{c} clips · {s} screenshots',
  theme: 'Theme', themeSystem: 'System', themeDark: 'Dark', themeLight: 'Light', themeAurora: 'Aurora', themeEmber: 'Ember', themeSakura: 'Sakura',
  liveWallpapers: 'Live wallpapers', customThemes: 'Your themes', classicThemes: 'Classic themes',
  themeBlackhole: 'Black hole', themeMinecraft: 'Minecraft', themeRain: 'Rain',
  wpNotInstalled: 'Not installed', addTheme: 'New theme', imageOrVideo: 'Image or video', fromWallpaperEngine: 'From Wallpaper Engine', wpFolder: 'Wallpaper folder…',
  bgDim: 'Darken background', bgDimHint: 'Keeps text readable on bright wallpapers', bgFx: 'Reactive UI', bgFxHint: 'Panels pick up the wallpaper’s light and clicks get effects',
  bgSound: 'Video sound', bgVolume: 'Video volume', themeProfile: 'Theme profile', uiBase: 'Interface', accentAuto: 'From the wallpaper',
  kindImage: 'Image', kindVideo: 'Video', kindWeb: 'Web', kindScene: 'Scene', wpUnsupported: 'This wallpaper type is not supported (only scene, video and web).',
  searchWallpapers: 'Search wallpapers…', customTheme: 'Custom theme', save: 'Save', name: 'Name',
  wpMissing: 'This wallpaper is not installed in Wallpaper Engine.', wpFailed: 'The wallpaper could not be loaded.', wpOpenWorkshop: 'Open in Steam',
  accent: 'Accent color', accentDefault: 'Theme default', animations: 'Animations', hoverPreview: 'Preview clips on hover', compactCards: 'Compact grid',
  overlay: 'In-game notifications', overlayHint: 'Small, click-through popups that never steal focus from your game.',
  overlayPosition: 'Position', sound: 'Sound effects', soundVolume: 'Sound volume', test: 'Test',
  version: 'Version {v}', checkUpdates: 'Check for updates', checking: 'Checking…', upToDate: 'You are up to date', autoUpdate: 'Check for updates automatically',
  updateAvailable: 'Reverse {v} is available', updateNow: 'Update now', updating: 'Updating… {p}%', later: 'Later',
  updateHint: 'Installs in the background and restarts Reverse — no setup wizard.',
  otherApps: 'Other apps', appDownloaderDesc: 'Download videos and music from YouTube, TikTok and other sites, with trimming and a gallery.',
  appDownload: 'Download', appDownloading: 'Downloading… {p}%', appOpen: 'Open', appShow: 'Show in folder', appDownloaded: 'Saved to Downloads', appDownloadFailed: 'Download failed: {e}',
  welcomeTitle: 'Welcome to Reverse', welcomeText: 'Reverse keeps the last moments of your gameplay ready to save — with almost zero performance impact.',
  welcomeStep1: 'Press {clip} to save a clip', welcomeStep2: 'Press {shot} for a screenshot', welcomeStep3: 'Choose game window or full screen in the popup',
  getStarted: "Let's go", pickTheme: 'Pick a look',
  clipSaved: 'Clip saved', shotSaved: 'Screenshot saved', saving: 'Saving clip…', copiedToClipboard: 'Copied to clipboard',
  gameWindow: 'Game window', fullScreen: 'Full screen', pressAgain: 'press again to switch',
  minimize: 'Minimize', maximize: 'Maximize', close: 'Close', quit: 'Quit Reverse',
  noAudio: 'no audio', on: 'On', off: 'Off', seconds: 's', minutes: 'min',
  // screen recorder
  recordScreen: 'Record screen', stopRecording: 'Stop recording', recSaving: 'Saving recording…', recSaved: 'Recording saved',
  hotkeyRecord: 'Start / stop screen recording', sRecorder: 'Screen recorder',
  recIndicator: 'Show recording indicator', recIndicatorHint: 'A red dot and timer in the corner of your screen. It never shows up in recordings, clips or screenshots.',
  recIndicatorPos: 'Indicator position', recHint: 'Records until you press the hotkey again — as smooth as clips, with no extra GPU load.',
  posTopLeft: 'Top left', posTopRight: 'Top right', posBottomLeft: 'Bottom left', posBottomRight: 'Bottom right', posTopCenter: 'Top center',
  // achievements
  sAchievements: 'Steam achievements', achievementClips: 'Clip Steam achievements automatically',
  achievementClipsHint: 'When you unlock an achievement in a Steam game, Reverse saves a clip of that moment.',
  achievementSeconds: 'Clip length', achievementAfter: 'Keep recording after the unlock', achievementClip: 'Achievement clipped',
  achievementSteamMissing: 'Steam was not found on this PC.',
};

const hu = {
  library: 'Médiatár', settings: 'Beállítások', clips: 'Klipek', screenshots: 'Képek', all: 'Összes', favorites: 'Kedvencek',
  search: 'Keresés…', allGames: 'Minden játék', sortNewest: 'Legújabb', sortOldest: 'Legrégebbi', sortLargest: 'Legnagyobb', sortLongest: 'Leghosszabb',
  openFolder: 'Mappa megnyitása', saveClip: 'Klip mentése', screenshot: 'Képernyőkép',
  recording: 'Felvétel', recordingOff: 'Felvétel szüneteltetve', starting: 'Indítás…', error: 'Hiba',
  lastSeconds: 'Utolsó {t}', pause: 'Szünet', resume: 'Folytatás', gameTracked: 'A játék ablakát a háttérben is rögzíti',
  today: 'Ma', yesterday: 'Tegnap', thisWeek: 'Ezen a héten', earlier: 'Korábban',
  emptyTitle: 'Még nincs klip', emptyText: 'Nyomd meg a {clip} gombot játék közben az utolsó {t} mentéséhez, vagy a {shot} gombot egy képernyőképhez.',
  noResults: 'Nincs találat.',
  rename: 'Átnevezés', favorite: 'Kedvenc', unfavorite: 'Kedvenc törlése', copy: 'Másolás', copied: 'Vágólapra másolva',
  showInFolder: 'Megjelenítés mappában', delete: 'Törlés', open: 'Megnyitás', selected: '{n} kijelölve', selectAll: 'Összes kijelölése', clear: 'Törlés',
  deleteConfirm: '{n} elem áthelyezése a Lomtárba?', cancel: 'Mégse', deleted: 'Áthelyezve a Lomtárba',
  back: 'Vissza', edit: 'Szerkesztés', trim: 'Vágás', export: 'Exportálás', exporting: 'Exportálás… {p}%', exported: 'Mentve',
  mode: 'Mód', fast: 'Gyors', precise: 'Pontos', fastHint: 'Azonnali, minőségvesztés nélkül, a legközelebbi másodpercnél vág.',
  preciseHint: 'Képkocka-pontos, a videókártyád kódolja újra.', resolution: 'Felbontás', original: 'Eredeti',
  size: 'Fájlméret', noLimit: 'Nincs korlát', discord: 'Discord', audio: 'Hang', allTracks: 'Minden sáv', mixOnly: 'Csak a mix', mute: 'Néma',
  fps: 'Képkockasebesség', saveAsNew: 'Mentés új klipként', replaceOriginal: 'Eredeti felülírása', title: 'Cím',
  duration: 'Hossz', start: 'Eleje', end: 'Vége', setIn: 'Kezdőpont (I)', setOut: 'Végpont (O)', resetTrim: 'Visszaállítás',
  speed: 'Sebesség', fullscreen: 'Teljes képernyő', zoomFit: 'Igazítás', zoom100: '100%',
  sGeneral: 'Általános', sRecording: 'Felvétel', sAudio: 'Hang', sHotkeys: 'Gyorsbillentyűk', sScreenshots: 'Képernyőképek',
  sStorage: 'Tárhely', sAppearance: 'Megjelenés', sNotifications: 'Értesítések', sAbout: 'Frissítések és névjegy',
  autostart: 'Indítás a Windows-zal', autostartHint: 'A Reverse csendben fut a tálcán, és mindig kész klippelni.',
  startMinimized: 'Indítás tálcára kicsinyítve', closeToTray: 'Az ablak bezárásakor a Reverse tovább fut a tálcán',
  closeToTrayHint: 'Az ablak teljesen kitöltődik a memóriából, így háttérben csak pár MB-ot használ.',
  language: 'Nyelv', langAuto: 'Rendszer', highPriority: 'Magas prioritású felvétel', highPriorityHint: 'Akadásmentes felvétel akkor is, ha a játék 100%-on hajtja a videókártyát.',
  bufferEnabled: 'Visszajátszás-puffer', bufferEnabledHint: 'Folyamatosan rögzít a háttérben, így elmentheted, ami épp történt.',
  clipClipboard: 'Új klipek vágólapra másolása', clipClipboardHint: 'A friss klipet Ctrl+V-vel egyből beillesztheted Discordba',
  clipLength: 'Klip hossza', clipLengthHint: 'Ennyi mentődik a klip gomb megnyomásakor (akár 30 perc).',
  captureTarget: 'Mit rögzítsen', targetAsk: 'Kérdezzen mindig', targetGame: 'Játékablak', targetScreen: 'Teljes képernyő',
  targetHint: 'Kérdezésnél egy kis doboz jelenik meg játék közben: nyomd meg újra a gombot a váltáshoz, vagy csak várj.',
  askTimeout: 'Automatikus jóváhagyás', monitor: 'Kijelző', fpsLabel: 'FPS', encoder: 'Kódoló', encoderAuto: 'Automatikus',
  unavailable: 'nem elérhető', bitrate: 'Bitráta', bitrateHint: 'Nagyobb = élesebb kép és nagyobb fájlok.',
  rateControl: 'Bitráta mód', cbr: 'Állandó (CBR)', vbr: 'Változó (VBR)', preset: 'Kódolási profil',
  performance: 'Teljesítmény', balanced: 'Kiegyensúlyozott', quality: 'Minőség', captureCursor: 'Egérkurzor rögzítése',
  constantFps: 'Állandó képkockasebesség', constantFpsHint: 'Videószerkesztőkhöz a legjobb. Kikapcsolva kicsit kisebb fájlok.',
  bufferDisk: 'A puffer kb. {s} lemezterületet használ', native: 'Natív',
  systemAudio: 'Játék és rendszerhang', microphone: 'Mikrofon', device: 'Eszköz', defaultDevice: 'Alapértelmezett eszköz', volume: 'Hangerő',
  separateTracks: 'Külön hangsávok', separateTracksHint: 'A rendszerhang és a mikrofon külön sávra is kerül (szerkesztéshez remek).',
  audioBitrate: 'Hangminőség',
  hotkeyClip: 'Klip mentése', hotkeyShot: 'Képernyőkép', hotkeyHint: 'Kattints, majd nyomd le a billentyűkombinációt. Esc a megszakításhoz.',
  pressKeys: 'Nyomj egy gombot…', hotkeyTaken: 'Ezt a gyorsbillentyűt egy másik program használja.', notSet: 'Nincs beállítva',
  shotFormat: 'Formátum', shotQuality: 'JPG minőség', shotClipboard: 'Képernyőképek másolása a vágólapra',
  libraryFolder: 'Médiatár mappa', bufferFolder: 'Puffer mappa', bufferFolderHint: 'SSD ajánlott. Csak akkor módosítsd, ha szükséges.',
  change: 'Módosítás', reset: 'Alaphelyzet', storageLimit: 'Médiatár méretkorlát', storageLimitHint: 'Ha betelik, a legrégebbi nem kedvenc klipek automatikusan törlődnek.',
  unlimited: 'Korlátlan', used: '{u} foglalt', free: '{f} szabad', items: '{c} klip · {s} kép',
  theme: 'Téma', themeSystem: 'Rendszer', themeDark: 'Sötét', themeLight: 'Világos', themeAurora: 'Aurora', themeEmber: 'Parázs', themeSakura: 'Sakura',
  liveWallpapers: 'Élő hátterek', customThemes: 'Saját témák', classicThemes: 'Klasszikus témák',
  themeBlackhole: 'Fekete lyuk', themeMinecraft: 'Minecraft', themeRain: 'Eső',
  wpNotInstalled: 'Nincs telepítve', addTheme: 'Új téma', imageOrVideo: 'Kép vagy videó', fromWallpaperEngine: 'Wallpaper Engine-ből', wpFolder: 'Háttér mappa…',
  bgDim: 'Háttér sötétítése', bgDimHint: 'Világos háttereken is jól olvasható marad a szöveg', bgFx: 'Reagáló felület', bgFxHint: 'A panelek átveszik a háttér fényét, a kattintásoknak effektje van',
  bgSound: 'Videó hangja', bgVolume: 'Videó hangereje', themeProfile: 'Téma profil', uiBase: 'Felület', accentAuto: 'A háttérből',
  kindImage: 'Kép', kindVideo: 'Videó', kindWeb: 'Web', kindScene: 'Jelenet', wpUnsupported: 'Ez a háttértípus nem támogatott (csak jelenet, videó és web).',
  searchWallpapers: 'Háttér keresése…', customTheme: 'Saját téma', save: 'Mentés', name: 'Név',
  wpMissing: 'Ez a háttér nincs telepítve a Wallpaper Engine-ben.', wpFailed: 'A háttér nem tölthető be.', wpOpenWorkshop: 'Megnyitás Steamben',
  accent: 'Kiemelőszín', accentDefault: 'Téma alapértelmezett', animations: 'Animációk', hoverPreview: 'Klip előnézet ráhúzáskor', compactCards: 'Kompakt rács',
  overlay: 'Játékon belüli értesítések', overlayHint: 'Kicsi, átkattintható ablakok, amelyek sosem veszik el a fókuszt a játéktól.',
  overlayPosition: 'Pozíció', sound: 'Hangeffektek', soundVolume: 'Effekt hangerő', test: 'Teszt',
  version: 'Verzió: {v}', checkUpdates: 'Frissítések keresése', checking: 'Keresés…', upToDate: 'A legfrissebb verziót használod', autoUpdate: 'Frissítések automatikus keresése',
  updateAvailable: 'Elérhető a Reverse {v}', updateNow: 'Frissítés most', updating: 'Frissítés… {p}%', later: 'Később',
  updateHint: 'A háttérben települ és újraindítja a Reverse-t — nincs telepítővarázsló.',
  otherApps: 'Más appjaim', appDownloaderDesc: 'Videók és zenék letöltése YouTube-ról, TikTokról és más oldalakról, vágással és galériával.',
  appDownload: 'Letöltés', appDownloading: 'Letöltés… {p}%', appOpen: 'Megnyitás', appShow: 'Mutasd a mappában', appDownloaded: 'Elmentve a Letöltések mappába', appDownloadFailed: 'A letöltés nem sikerült: {e}',
  welcomeTitle: 'Üdv a Reverse-ben', welcomeText: 'A Reverse mindig készenlétben tartja a játékod utolsó pillanatait — szinte nulla teljesítményvesztéssel.',
  welcomeStep1: '{clip} — klip mentése', welcomeStep2: '{shot} — képernyőkép', welcomeStep3: 'A felugró dobozban választhatsz: játékablak vagy teljes képernyő',
  getStarted: 'Kezdjük', pickTheme: 'Válassz kinézetet',
  clipSaved: 'Klip mentve', shotSaved: 'Képernyőkép mentve', saving: 'Klip mentése…', copiedToClipboard: 'Vágólapra másolva',
  gameWindow: 'Játékablak', fullScreen: 'Teljes képernyő', pressAgain: 'nyomd meg újra a váltáshoz',
  minimize: 'Kis méret', maximize: 'Teljes méret', close: 'Bezárás', quit: 'Kilépés a Reverse-ből',
  noAudio: 'hang nélkül', on: 'Be', off: 'Ki', seconds: 'mp', minutes: 'perc',
  recordScreen: 'Képernyő felvétele', stopRecording: 'Felvétel leállítása', recSaving: 'Felvétel mentése…', recSaved: 'Felvétel mentve',
  hotkeyRecord: 'Képernyőfelvétel indítása / leállítása', sRecorder: 'Képernyőfelvevő',
  recIndicator: 'Felvétel jelző mutatása', recIndicatorHint: 'Piros pont és időzítő a képernyő sarkában. Sosem látszik a felvételeken, klipeken és képeken.',
  recIndicatorPos: 'Jelző pozíciója', recHint: 'Addig vesz, amíg újra meg nem nyomod a gombot — ugyanolyan smooth, mint a klipek, extra GPU terhelés nélkül.',
  posTopLeft: 'Bal felül', posTopRight: 'Jobb felül', posBottomLeft: 'Bal alul', posBottomRight: 'Jobb alul', posTopCenter: 'Középen felül',
  sAchievements: 'Steam achievementek', achievementClips: 'Steam achievementek automatikus klippelése',
  achievementClipsHint: 'Ha egy Steames játékban megszerzel egy achievementet, a Reverse elmenti azt a pillanatot.',
  achievementSeconds: 'Klip hossza', achievementAfter: 'Ennyit vegyen még utána', achievementClip: 'Achievement klippelve',
  achievementSteamMissing: 'A Steam nem található ezen a gépen.',
};

const dicts = { en, hu };

export function resolveLang(setting) {
  if (setting === 'hu' || setting === 'en') return setting;
  return (navigator.language || 'en').toLowerCase().startsWith('hu') ? 'hu' : 'en';
}

export function makeT(lang) {
  const d = dicts[lang] || en;
  return (key, vars) => {
    let s = d[key] ?? en[key] ?? key;
    if (vars) for (const k in vars) s = s.replaceAll(`{${k}}`, vars[k]);
    return s;
  };
}

export function fmtDuration(sec, lang) {
  sec = Math.max(0, sec || 0);
  const m = Math.floor(sec / 60);
  const s = Math.floor(sec % 60);
  const h = Math.floor(m / 60);
  if (h) return `${h}:${String(m % 60).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
  return `${m}:${String(s).padStart(2, '0')}`;
}

export function fmtLength(sec, t) {
  if (sec < 60) return `${sec} ${t('seconds')}`;
  const m = sec / 60;
  return `${Number.isInteger(m) ? m : m.toFixed(1)} ${t('minutes')}`;
}

export function fmtBytes(b) {
  if (!b) return '0 B';
  const u = ['B', 'KB', 'MB', 'GB', 'TB'];
  const i = Math.min(u.length - 1, Math.floor(Math.log(b) / Math.log(1024)));
  return `${(b / 1024 ** i).toFixed(i >= 3 ? 1 : 0)} ${u[i]}`;
}

export function prettyKey(k) {
  if (!k) return '';
  return k
    .split('+')
    .map((p) => p.replace(/^Key/, '').replace(/^Digit/, '').replace('CommandOrControl', 'Ctrl').replace('Numpad', 'Num '))
    .join(' + ');
}
