//! Thin, safe-ish wrappers around the Win32 APIs Reverse needs.

use serde::Serialize;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

use windows::core::{Interface, BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, Serialize, Default, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn intersect(&self, o: &Rect) -> Option<Rect> {
        let x1 = self.x.max(o.x);
        let y1 = self.y.max(o.y);
        let x2 = (self.x + self.w).min(o.x + o.w);
        let y2 = (self.y + self.h).min(o.y + o.h);
        (x2 > x1 && y2 > y1).then(|| Rect { x: x1, y: y1, w: x2 - x1, h: y2 - y1 })
    }
    pub fn area(&self) -> i64 {
        self.w as i64 * self.h as i64
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub id: String,
    pub label: String,
    #[serde(skip)]
    pub handle: isize,
    pub rect: Rect,
    pub primary: bool,
    pub refresh: u32,
}

fn wide_to_string(w: &[u16]) -> String {
    let end = w.iter().position(|&c| c == 0).unwrap_or(w.len());
    String::from_utf16_lossy(&w[..end])
}

pub fn monitors() -> Vec<MonitorInfo> {
    unsafe extern "system" fn cb(h: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let list = &mut *(data.0 as *mut Vec<MonitorInfo>);
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(h, &mut mi as *mut _ as *mut MONITORINFO).as_bool() {
            let r = mi.monitorInfo.rcMonitor;
            let id = wide_to_string(&mi.szDevice);
            let mut dm = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
            let refresh = if EnumDisplaySettingsW(windows::core::PCWSTR(mi.szDevice.as_ptr()), ENUM_CURRENT_SETTINGS, &mut dm).as_bool() {
                dm.dmDisplayFrequency
            } else {
                60
            };
            let primary = mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0;
            let rect = Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top };
            let n = list.len() + 1;
            list.push(MonitorInfo {
                label: format!("Display {n} · {}×{} @ {}Hz", rect.w, rect.h, refresh),
                id,
                handle: h.0 as isize,
                rect,
                primary,
                refresh,
            });
        }
        BOOL(1)
    }
    let mut list: Vec<MonitorInfo> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&mut list as *mut _ as isize));
    }
    list
}

/// Resolve the monitor setting ("primary" or a device id) to a monitor.
pub fn find_monitor(id: &str) -> Option<MonitorInfo> {
    let all = monitors();
    all.iter()
        .find(|m| m.id == id)
        .or_else(|| all.iter().find(|m| m.primary))
        .or_else(|| all.first())
        .cloned()
}

#[link(name = "kernel32")]
extern "system" {
    fn GetTickCount64() -> u64;
    fn QueryUnbiasedInterruptTime(t: *mut u64) -> i32;
}

/// Milliseconds the PC has spent in sleep or hibernation since boot. (The
/// tick count includes that time, the unbiased interrupt time does not.) A
/// busy system that merely stalls for a while does not count.
pub fn asleep_ms() -> u64 {
    unsafe {
        let mut unbiased = 0u64;
        QueryUnbiasedInterruptTime(&mut unbiased);
        GetTickCount64().saturating_sub(unbiased / 10_000)
    }
}

/// The Desktop Duplication output index of a monitor, as ffmpeg's ddagrab
/// counts it: outputs of the default (first) adapter. None if the monitor is
/// driven by another adapter.
pub fn dda_output_index(hmonitor: isize) -> Option<u32> {
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let adapter = factory.EnumAdapters1(0).ok()?;
        for i in 0..16 {
            let Ok(out) = adapter.EnumOutputs(i) else { break };
            if let Ok(desc) = out.GetDesc() {
                if desc.Monitor.0 as isize == hmonitor {
                    return Some(i);
                }
            }
        }
    }
    None
}

/// True when the window fills (≥ 98 %) the monitor it is on: fullscreen or
/// borderless fullscreen.
pub fn covers_monitor(w: &WindowInfo) -> bool {
    monitor_for_rect(&w.client).map(|m| w.client.intersect(&m.rect).map(|i| i.area()).unwrap_or(0) as f64 >= m.rect.area() as f64 * 0.98).unwrap_or(false)
}

pub fn monitor_for_rect(r: &Rect) -> Option<MonitorInfo> {
    let all = monitors();
    all.iter()
        .filter_map(|m| m.rect.intersect(r).map(|i| (i.area(), m)))
        .max_by_key(|(a, _)| *a)
        .map(|(_, m)| m.clone())
        .or_else(|| all.into_iter().find(|m| m.primary))
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    pub hwnd: usize,
    pub pid: u32,
    pub title: String,
    pub exe: String,
    pub client: Rect,
    pub is_desktop: bool,
    pub is_self: bool,
}

impl WindowInfo {
    /// A human friendly name for the game / app, used for clip names and filters.
    pub fn display_name(&self) -> String {
        if self.is_desktop {
            return "Desktop".into();
        }
        let stem = std::path::Path::new(&self.exe)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let title = self.title.trim();
        let name = if !title.is_empty() && title.chars().count() <= 48 { title.to_string() } else { stem };
        if name.is_empty() {
            "Unknown".into()
        } else {
            name
        }
    }
}

pub fn foreground_window() -> WindowInfo {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return WindowInfo { is_desktop: true, ..Default::default() };
    }
    window_info(hwnd.0 as usize)
}

fn hwnd_of(h: usize) -> windows::Win32::Foundation::HWND {
    windows::Win32::Foundation::HWND(h as *mut _)
}

pub fn window_info(h: usize) -> WindowInfo {
    unsafe {
        let hwnd = hwnd_of(h);
        let mut class = [0u16; 128];
        let n = GetClassNameW(hwnd, &mut class);
        let class = String::from_utf16_lossy(&class[..n.max(0) as usize]);
        let is_desktop = matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd");

        // InternalGetWindowText never sends WM_GETTEXT: GetWindowTextW does
        // for our own windows, which deadlocks when the UI thread is waiting
        // on a lock the caller holds.
        let mut title = [0u16; 512];
        let n = windows::Win32::UI::WindowsAndMessaging::InternalGetWindowText(hwnd, &mut title);
        let title = String::from_utf16_lossy(&title[..n.max(0) as usize]);

        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let exe = process_path(pid).unwrap_or_default();
        let is_self = pid == std::process::id();

        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        let mut pt = POINT { x: 0, y: 0 };
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut pt);
        let client = Rect { x: pt.x, y: pt.y, w: rc.right - rc.left, h: rc.bottom - rc.top };

        WindowInfo { hwnd: h, pid, title, exe, client, is_desktop, is_self }
    }
}

/// The window still exists and belongs to the same process.
pub fn window_alive(h: usize, pid: u32) -> bool {
    unsafe {
        let hwnd = hwnd_of(h);
        if !IsWindow(Some(hwnd)).as_bool() {
            return false;
        }
        let mut p = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut p));
        p == pid
    }
}

/// Apps that are never treated as games even when fullscreen.
const NOT_GAMES: &[&str] = &[
    "explorer", "chrome", "msedge", "firefox", "opera", "opera_gx", "brave", "vivaldi", "arc", "iexplore", "discord",
    "discordptb", "discordcanary", "spotify", "steam", "steamwebhelper", "epicgameslauncher", "battle.net", "riotclientux",
    "riotclientservices", "obs64", "obs32", "medal", "code", "devenv", "rider64", "idea64", "notepad", "notepad++",
    "winword", "excel", "powerpnt", "outlook", "onenote", "teams", "ms-teams", "slack", "telegram", "whatsapp", "zoom",
    "vlc", "mpv", "mpc-hc64", "mpc-be64", "potplayermini64", "wmplayer", "photos", "microsoft.photos", "applicationframehost",
    "systemsettings", "taskmgr", "searchhost", "searchapp", "shellexperiencehost", "startmenuexperiencehost", "textinputhost",
    "lockapp", "windowsterminal", "cmd", "powershell", "pwsh", "conhost", "mstsc", "claude", "reverse", "acrobat", "acrord32",
    "vmware", "virtualboxvm", "parsecd", "moonlight", "nvidia overlay", "gamebar", "xboxpcapp", "robloxstudiobeta",
    "unity", "unrealeditor", "blender", "photoshop", "premiere pro", "afterfx", "resolve", "figma", "notion", "obsidian",
];

/// Folders that only contain games.
const GAME_PATHS: &[&str] = &[
    "/steamapps/common/", "/epic games/", "/riot games/", "/battle.net/", "/ubisoft game launcher/games/",
    "/ea games/", "/electronic arts/", "/gog galaxy/games/", "/xboxgames/", "/roblox/versions/",
    "/games/", "/rockstar games/", "/minecraft/", "/.minecraft/", "/hoyoplay/", "/genshin impact/",
];

const GAME_EXES: &[&str] = &["javaw", "robloxplayerbeta", "minecraft.windows", "league of legends", "valorant-win64-shipping", "cs2", "fortniteclient-win64-shipping"];

/// Heuristic game detection (like Medal's, without a cloud database): a known
/// game folder / executable, or any app that covers its whole monitor and
/// isn't a browser, video player or other known non-game.
pub fn looks_like_game(w: &WindowInfo) -> bool {
    if w.is_desktop || w.is_self || w.exe.is_empty() || w.client.w < 320 || w.client.h < 240 {
        return false;
    }
    let exe_l = w.exe.to_lowercase().replace('\\', "/");
    let stem = std::path::Path::new(&exe_l).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    if GAME_EXES.contains(&stem.as_str()) {
        return true;
    }
    if NOT_GAMES.contains(&stem.as_str()) || exe_l.starts_with("c:/windows/") || exe_l.contains("/windowsapps/microsoft.") {
        return false;
    }
    if GAME_PATHS.iter().any(|p| exe_l.contains(p)) {
        return true;
    }
    // Fullscreen / borderless fullscreen.
    monitor_for_rect(&w.client).map(|m| w.client.area() as f64 >= m.rect.area() as f64 * 0.98).unwrap_or(false)
}

fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}

// ---------------------------------------------------------------------------
// Child process helpers
// ---------------------------------------------------------------------------

struct Job(HANDLE);
unsafe impl Send for Job {}
unsafe impl Sync for Job {}

/// A job object with KILL_ON_JOB_CLOSE: every ffmpeg we start is assigned to
/// it, so if Reverse crashes or is killed (e.g. by the updater) no orphaned
/// encoder keeps running in the background.
fn job() -> Option<HANDLE> {
    static JOB: OnceLock<Option<Job>> = OnceLock::new();
    JOB.get_or_init(|| unsafe {
        let h = CreateJobObjectW(None, None).ok()?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            h,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const _,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
        .ok()?;
        Some(Job(h))
    })
    .as_ref()
    .map(|j| j.0)
}

pub fn attach_to_job(child: &std::process::Child) {
    use std::os::windows::io::AsRawHandle;
    if let Some(j) = job() {
        unsafe {
            let _ = AssignProcessToJobObject(j, HANDLE(child.as_raw_handle()));
        }
    }
}

pub fn set_high_priority(child: &std::process::Child) {
    use std::os::windows::io::AsRawHandle;
    unsafe {
        let _ = SetPriorityClass(HANDLE(child.as_raw_handle()), ABOVE_NORMAL_PRIORITY_CLASS);
    }
}

pub fn ffmpeg_path() -> PathBuf {
    static P: OnceLock<PathBuf> = OnceLock::new();
    P.get_or_init(|| {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let p = dir.join("ffmpeg.exe");
                if p.exists() {
                    return p;
                }
            }
        }
        PathBuf::from("ffmpeg")
    })
    .clone()
}

/// An ffmpeg command that never flashes a console window.
pub fn ffmpeg() -> Command {
    let mut c = Command::new(ffmpeg_path());
    c.creation_flags(CREATE_NO_WINDOW);
    c.args(["-hide_banner", "-nostdin", "-y"]);
    c
}

pub fn reveal_in_explorer(path: &std::path::Path) {
    let _ = Command::new("explorer")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn();
}

// ---------------------------------------------------------------------------
// Instant screenshots via DXGI Desktop Duplication (no ffmpeg start-up cost)
// ---------------------------------------------------------------------------

pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Tightly packed BGRA pixels.
    pub bgra: Vec<u8>,
}

pub fn grab_monitor(monitor: &MonitorInfo) -> Result<Frame, String> {
    unsafe { grab_monitor_inner(monitor).map_err(|e| format!("Desktop capture failed: {e}")) }
}

unsafe fn grab_monitor_inner(monitor: &MonitorInfo) -> windows::core::Result<Frame> {
    let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
    let mut ai = 0;
    while let Ok(adapter) = factory.EnumAdapters1(ai) {
        ai += 1;
        let mut oi = 0;
        while let Ok(output) = adapter.EnumOutputs(oi) {
            oi += 1;
            let desc = output.GetDesc()?;
            if desc.Monitor.0 as isize != monitor.handle {
                continue;
            }
            let mut device: Option<ID3D11Device> = None;
            let mut ctx: Option<ID3D11DeviceContext> = None;
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut ctx),
            )?;
            let device = device.unwrap();
            let ctx = ctx.unwrap();

            let dup = match output.cast::<IDXGIOutput5>() {
                Ok(o5) => o5.DuplicateOutput1(&device, 0, &[DXGI_FORMAT_B8G8R8A8_UNORM]),
                Err(_) => output.cast::<IDXGIOutput1>()?.DuplicateOutput(&device),
            }
            .or_else(|_| output.cast::<IDXGIOutput1>()?.DuplicateOutput(&device))?;

            // The first frame after creating a duplication contains the full
            // desktop image, so this normally returns immediately.
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut res: Option<IDXGIResource> = None;
            let mut last_err = None;
            for _ in 0..3 {
                match dup.AcquireNextFrame(400, &mut info, &mut res) {
                    Ok(()) => {
                        last_err = None;
                        break;
                    }
                    Err(e) => last_err = Some(e),
                }
            }
            if let Some(e) = last_err {
                return Err(e);
            }
            let tex: ID3D11Texture2D = res.ok_or_else(windows::core::Error::from_win32)?.cast()?;
            let mut td = D3D11_TEXTURE2D_DESC::default();
            tex.GetDesc(&mut td);
            let sd = D3D11_TEXTURE2D_DESC {
                Width: td.Width,
                Height: td.Height,
                MipLevels: 1,
                ArraySize: 1,
                Format: td.Format,
                SampleDesc: td.SampleDesc,
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
            };
            let mut staging: Option<ID3D11Texture2D> = None;
            device.CreateTexture2D(&sd, None, Some(&mut staging))?;
            let staging = staging.unwrap();
            ctx.CopyResource(&staging, &tex);
            let _ = dup.ReleaseFrame();

            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let (w, h) = (td.Width as usize, td.Height as usize);
            let mut out = vec![0u8; w * h * 4];
            let src = std::slice::from_raw_parts(mapped.pData as *const u8, mapped.RowPitch as usize * h);
            for y in 0..h {
                let s = &src[y * mapped.RowPitch as usize..][..w * 4];
                out[y * w * 4..][..w * 4].copy_from_slice(s);
            }
            ctx.Unmap(&staging, 0);
            return Ok(Frame { width: w as u32, height: h as u32, bgra: out });
        }
    }
    Err(windows::core::Error::from_win32())
}
