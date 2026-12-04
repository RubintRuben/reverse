// Dev-only: lets the UI run in a normal browser (npm run dev) with fake data,
// so the design can be previewed without the native app. Never bundled into
// Tauri builds because it is only imported when Tauri is absent in dev mode.
import { mockIPC, mockConvertFileSrc, mockWindows } from '@tauri-apps/api/mocks';

export function installMocks() {
  mockWindows('main');
  mockConvertFileSrc('windows');
  const now = Date.now();
  const games = ['Counter-Strike 2', 'Minecraft', 'Valorant', 'Rocket League'];
  const items = Array.from({ length: 14 }, (_, i) => ({
    id: `Clips/clip${i}.mp4`,
    kind: i % 5 === 4 ? 'screenshot' : 'clip',
    path: `C:/clip${i}.mp4`,
    title: `${games[i % 4]} ${new Date(now - i * 7e6).toISOString().slice(0, 16).replace('T', ' ')}`,
    game: games[i % 4],
    created: now - i * 7e6,
    size: 2e7 + i * 3e6,
    duration: 30 + (i % 3) * 15,
    width: 1920,
    height: 1080,
    favorite: i % 6 === 1,
    thumb: null,
  }));
  let settings = {
    language: 'auto', autostart: true, startMinimized: true, closeToTray: true, checkUpdates: false, onboarded: true,
    theme: 'system', accent: '', animations: true, hoverPreview: true, compactCards: false,
    bufferEnabled: true, clipSeconds: 30, monitor: 'primary', captureTarget: 'ask', askTimeoutMs: 3000, fps: 60,
    resolution: 'native', encoder: 'auto', rateControl: 'cbr', bitrateMbps: 30, qualityPreset: 'balanced',
    captureCursor: false, constantFps: true, recordSystemAudio: true, systemDevice: '', systemVolume: 1, recordMic: false,
    micDevice: '', micVolume: 1, separateTracks: false, audioBitrateKbps: 192, hotkeyClip: 'F8', hotkeyScreenshot: 'F7', hotkeyRecord: 'F9', recordIndicator: true, recordIndicatorPosition: 'top-left',
    achievementClips: true, achievementSeconds: 20, achievementAfterSeconds: 3, customThemes: [], backgroundVolume: 0.4, backgroundMuted: true, backgroundDim: 0.35,
    screenshotFormat: 'png', screenshotQuality: 92, screenshotClipboard: true, clipClipboard: false, backgroundFx: true, libraryDir: 'C:\\Users\\you\\Videos\\Reverse',
    bufferDir: '', storageLimitGb: 0, overlayNotifications: true, overlayPosition: 'top-right', soundEnabled: true,
    soundVolume: 0.6, highPriority: true,
  };
  const handlers = {
    get_settings: () => settings,
    set_settings: ({ settings: s }) => (settings = s),
    get_status: () => ({ state: 'recording', encoder: 'h264_nvenc', width: 1920, height: 1080, fps: 60, seconds: 30, monitor: 'Display 1', audio: true, game: 'Counter-Strike 2', enabled: true, hotkeyErrors: [], recordingSince: null, recordingSaving: false }),
    toggle_recording: () => null,
    library_list: () => items,
    list_monitors: () => [{ id: '\\\\.\\DISPLAY1', label: 'Display 1 · 1920×1080 @ 144Hz', primary: true }],
    list_audio_devices: () => ({ outputs: [{ id: 'a', name: 'Speakers (Realtek)' }], inputs: [{ id: 'b', name: 'Microphone (USB)' }] }),
    list_encoders: () => ({ active: 'h264_nvenc', list: [{ id: 'h264_nvenc', label: 'NVIDIA NVENC · H.264', available: true }, { id: 'h264_amf', label: 'AMD AMF · H.264', available: false }] }),
    storage_info: () => ({ libraryBytes: 4.2e9, clips: 11, screenshots: 3, bufferEstimateBytes: 2.3e8, freeBytes: 3.1e11, bufferFreeBytes: 3.1e11, libraryDir: settings.libraryDir, bufferDir: 'C:\\Users\\you\\AppData\\Local\\app.reverse.clipper\\buffer' }),
    get_filmstrip: () => '',
    app_release: () => ({ version: '2.4.1', file: 'Downloader.exe', size: 80961358 }),
    app_download: () => new Promise((r) => setTimeout(() => r('C:\\Users\\you\\Downloads\\Downloader.exe'), 1500)),
    'plugin:app|version': () => '0.1.0',
    'plugin:event|listen': () => 1,
    'plugin:event|unlisten': () => null,
    'plugin:window|show': () => null,
    'plugin:window|is_maximized': () => false,
  };
  mockIPC((cmd, args) => (handlers[cmd] ? handlers[cmd](args) : null));
}
