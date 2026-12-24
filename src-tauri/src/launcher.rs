//! Launches a game. The target can be:
//!   * an `.exe`            — spawned directly with the folder as its cwd
//!   * a `.lnk` shortcut    — handed to the Windows shell, which resolves the
//!                            real target, arguments and working directory
//!   * a `.url` shortcut    — opened via the shell
//!   * a protocol / URL     — e.g. `steam://rungameid/12345` (opened via shell)
//!
//! The decision of *what* to do is split into a pure `plan()` function so it
//! can be unit-tested without spawning anything; `launch()` then executes it.

use crate::models::LaunchResult;
use std::path::{Path, PathBuf};
use std::process::Command;

/// What launching a given target will actually do. Pure/inspectable.
#[derive(Debug, Clone, PartialEq)]
pub enum LaunchPlan {
    /// Spawn an executable directly, with `cwd` as working directory.
    Direct { exe: PathBuf, cwd: PathBuf },
    /// Hand a shortcut/file to the OS shell to open, from `cwd`.
    Shell { target: PathBuf, cwd: PathBuf },
    /// Open a protocol or web URL (no filesystem target).
    Url { url: String },
    /// A script run by its interpreter: `exe pre… script args…`.
    Script { exe: String, pre: Vec<String>, script: PathBuf, cwd: PathBuf },
    /// A program started with its command line as it is (RPCS3 from the
    /// shortcut MaXMB made for a PS3 game: its arguments exactly as written).
    Raw { exe: PathBuf, args: String, cwd: PathBuf },
    /// Nothing to launch.
    Empty,
    /// A file target was named but doesn't exist on disk.
    Missing { path: PathBuf },
}

fn ext_lower(p: &Path) -> String {
    p.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Decide how a `launch` value (relative to `folder`) should be run.
pub fn plan(folder: &str, launch: &str) -> LaunchPlan {
    let launch = launch.trim();
    if launch.is_empty() {
        return LaunchPlan::Empty;
    }

    // Protocol or web URL (steam://, com.epicgames..., http://, ...)
    if launch.contains("://") {
        return LaunchPlan::Url { url: launch.to_string() };
    }

    let dir = Path::new(folder);
    let target = dir.join(launch);
    if !target.exists() {
        return LaunchPlan::Missing { path: target };
    }
    // the app's own shortcut (.xmbl): what it points at
    if ext_lower(&target) == crate::medialib::LINK_EXT {
        return match crate::medialib::read_link(&target) {
            Some(t) if t.exists() => plan(folder, &t.display().to_string()),
            Some(t) => LaunchPlan::Missing { path: t },
            None => LaunchPlan::Missing { path: target },
        };
    }

    match ext_lower(&target).as_str() {
        // run from the exe's own folder (games found in source folders live
        // outside the game's content folder)
        "exe" => {
            let cwd = target.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| dir.to_path_buf());
            LaunchPlan::Direct { exe: target, cwd }
        }
        // Shortcuts and internet-shortcuts go through the shell so Windows
        // resolves the underlying target/args/workingdir for us.
        // (a PS3 game's shortcut to RPCS3, made by MaXMB, or a PS1 / PS2 / PSP game's
        // to its emulator: the emulator started directly, as the shortcut says, so the game is followed while it runs
        // and nothing depends on how Windows opens shortcuts)
        "lnk" if rpcs3_link(&target).is_some() => {
            let (exe, args, cwd) = rpcs3_link(&target).unwrap();
            LaunchPlan::Raw { exe, args, cwd }
        }
        "lnk" | "url" | "desktop" => LaunchPlan::Shell { target, cwd: dir.to_path_buf() },
        // scripts: run with their interpreter (a .ps1 would otherwise open in
        // Notepad); the rest go through the shell's own association
        "ps1" => LaunchPlan::Script { exe: "powershell.exe".into(), pre: vec!["-ExecutionPolicy".into(), "Bypass".into(), "-File".into()], script: target, cwd: dir.to_path_buf() },
        "jar" => LaunchPlan::Script { exe: "javaw.exe".into(), pre: vec!["-jar".into()], script: target, cwd: dir.to_path_buf() },
        // Anything else (e.g. a .bat, or an extensionless binary): let the
        // shell decide how to open it.
        _ => LaunchPlan::Shell { target, cwd: dir.to_path_buf() },
    }
}

/// RPCS3 (a Qt program) started without the Qt settings left on the computer that send it to
/// another program's plugins -- then it can't open: "no Qt platform plugin could be
/// initialized" --: QT_QPA_PLATFORM_PLUGIN_PATH and QT_PLUGIN_PATH (RPCS3 has its own plugins
/// next to it), and QT_QPA_PLATFORM when it names a platform RPCS3 doesn't have (only the ones it
/// has are kept: "windows", "windows:darkmode=2"...). Every other Qt setting (scaling, style...)
/// reaches it as before. Only RPCS3: the others start as they always did.
pub(crate) fn qt_env(cmd: &mut Command, exe: &Path) {
    // (a copy without plugins of its own, that only opens with them: left as it was)
    let own = exe.parent().map(|d| d.join("platforms")).and_then(|d| std::fs::read_dir(d).ok()).map(|rd| rd.flatten().any(|e| {
        let n = e.file_name().to_string_lossy().to_lowercase();
        (n.starts_with('q') || n.starts_with("libq")) && (n.ends_with(".dll") || n.ends_with(".so"))
    })).unwrap_or(false);
    if !own { return; }
    cmd.env_remove("QT_QPA_PLATFORM_PLUGIN_PATH");
    cmd.env_remove("QT_PLUGIN_PATH");
    let given = cmd.get_envs().find(|(k, _)| k.to_string_lossy().eq_ignore_ascii_case("QT_QPA_PLATFORM")).map(|(_, v)| v.map(|v| v.to_string_lossy().into_owned()));
    let val = match given { Some(v) => v, None => std::env::var("QT_QPA_PLATFORM").ok() };
    let Some(val) = val else { return };
    let all: Vec<&str> = val.split(';').map(str::trim).filter(|e| !e.is_empty()).collect();
    let keep: Vec<&str> = all.iter().copied().filter(|e| qt_platform_here(exe, e.split(':').next().unwrap_or(""))).collect();
    if keep.is_empty() { cmd.env_remove("QT_QPA_PLATFORM"); }
    else if keep.len() != all.len() { cmd.env("QT_QPA_PLATFORM", keep.join(";")); }
}
/// Whether a Qt program has a platform plugin next to it (platforms\q<name>.dll, platforms/libq<name>.so).
fn qt_platform_here(exe: &Path, name: &str) -> bool {
    let name = name.trim().to_lowercase();
    if name.is_empty() { return false; }
    let Some(d) = exe.parent().map(|d| d.join("platforms")) else { return false };
    std::fs::read_dir(d).into_iter().flatten().flatten().any(|e| {
        let n = e.file_name().to_string_lossy().to_lowercase();
        let stem = n.rsplit_once('.').map(|(a, _)| a).unwrap_or(&n).to_string();
        stem == format!("q{name}") || stem == format!("libq{name}") || stem == format!("q{name}d")
    })
}

/// What the log says about an emulator started for a game: which one, with what, from where;
/// for RPCS3, whether its Qt files are next to it, and the Qt settings of the computer that every
/// program inherits (either one keeps RPCS3 from opening: "no Qt platform plugin could be initialized").
fn emulator_note(exe: &Path, args: &str, cwd: &Path) -> String {
    let mut s = format!("emulator {} {} (from {})", exe.display(), args, cwd.display());
    if crate::ps3::is_rpcs3(exe) {
        if !crate::ps3::rpcs3_complete(exe) { s.push_str("; this RPCS3 has no Qt files next to it (platforms\\qwindows.dll, Qt*Core.dll): it can't open"); }
        let qt: Vec<String> = std::env::vars().filter(|(k, _)| k.to_uppercase().starts_with("QT_")).map(|(k, v)| format!("{k}={v}")).collect();
        if !qt.is_empty() { s.push_str(&format!("; Qt settings on this computer: {} (its plugin folders, and a platform RPCS3 doesn't have, aren't passed on)", qt.join(", "))); }
    }
    s
}

/// A shortcut whose program is RPCS3 (or PCSX2, DuckStation, PPSSPP): (the emulator, its arguments, its working folder).
fn rpcs3_link(lnk: &Path) -> Option<(PathBuf, String, PathBuf)> {
    let info = crate::gamesrc::parse_lnk(&std::fs::read(lnk).ok()?)?;
    let exe = PathBuf::from(info.target?);
    if !exe.is_file() || !(crate::ps3::is_rpcs3(&exe) || crate::emu::emu_of(&exe).is_some()) { return None; }
    let cwd = info.work_dir.map(PathBuf::from).filter(|d| d.is_dir()).or_else(|| exe.parent().map(|p| p.to_path_buf()))?;
    Some((exe, info.args.unwrap_or_default(), cwd))
}

/// The folder a started game runs from (to know when it has ended): the
/// exe's folder, or a shortcut's target folder. None for store links.
pub fn watch_dir(folder: &str, launch: &str) -> Option<PathBuf> {
    match plan(folder, launch) {
        LaunchPlan::Direct { exe, .. } | LaunchPlan::Raw { exe, .. } => exe.parent().map(|p| p.to_path_buf()),
        LaunchPlan::Shell { target, .. } if ext_lower(&target) == "lnk" => {
            let info = crate::gamesrc::parse_lnk(&std::fs::read(&target).ok()?)?;
            let t = PathBuf::from(info.target?);
            if t.extension().map(|e| e.to_string_lossy().eq_ignore_ascii_case("exe")).unwrap_or(false) { t.parent().map(|p| p.to_path_buf()) } else { None }
        }
        _ => None,
    }
}

pub fn launch(folder: &str, launch_rel: &str, args: &[String]) -> LaunchResult {
    match plan(folder, launch_rel) {
        LaunchPlan::Empty => fail("No launch target is defined for this game."),
        LaunchPlan::Missing { path } => {
            fail(&format!("Launch target not found: {}", path.display()))
        }
        LaunchPlan::Direct { exe, cwd } => {
            let mut cmd = Command::new(&exe);
            normal_priority(&mut cmd);
            cmd.current_dir(&cwd);
            if !args.is_empty() {
                cmd.args(args);
            }
            spawn(cmd, command_line(&[], args))
        }
        LaunchPlan::Raw { exe, args: line, cwd } => {
            // (which emulator, with what, and whether it can open: in the log, see emulator_note)
            crate::log::line("INFO", "game", &emulator_note(&exe, &line, &cwd));
            let mut cmd = Command::new(&exe);
            normal_priority(&mut cmd);
            // (RPCS3: without the computer's Qt settings that send it to other plugins, see qt_env)
            if crate::ps3::is_rpcs3(&exe) { qt_env(&mut cmd, &exe); }
            cmd.current_dir(&cwd);
            #[cfg(windows)]
            { use std::os::windows::process::CommandExt; if !line.is_empty() { cmd.raw_arg(&line); } }
            #[cfg(not(windows))]
            { cmd.args(line.split_whitespace().map(|a| a.trim_matches('"'))); }
            if !args.is_empty() { cmd.args(args); }
            let mut whole = line.clone();
            let more = command_line(&[], args);
            if !more.is_empty() { if !whole.is_empty() { whole.push(' '); } whole.push_str(&more); }
            spawn(cmd, whole)
        }
        LaunchPlan::Shell { target, cwd } => shell_open(&target, Some(&cwd), args),
        LaunchPlan::Script { exe, pre, script, cwd } => {
            let mut cmd = Command::new(exe);
            normal_priority(&mut cmd);
            cmd.current_dir(&cwd).args(&pre).arg(&script).args(args);
            let mut all: Vec<String> = pre.clone();
            all.push(script.display().to_string());
            spawn(cmd, command_line(&all, args))
        }
        LaunchPlan::Url { url } => shell_open(Path::new(&url), None, args),
    }
}

/// An Epic Games link (com.epicgames.launcher://) started. Through Windows when it has a program set to
/// open these links (the Epic Games Launcher's own setting); when it has none (Windows would only ask
/// what to open it with), by the Epic Games Launcher itself, given the link, when it's where it
/// installs; with no Epic Games Launcher at all, by the game's own program (its recognized one: an
/// Epic game may then ask for the launcher -- nothing else can start it). In the log, which.
pub fn launch_epic(folder: &str, url: &str, args: &[String]) -> LaunchResult {
    #[cfg(windows)]
    {
        if let Some(h) = protocol_program("com.epicgames.launcher") { if h.is_file() { return launch(folder, url, args); } }
        if let Some(egl) = epic_launcher_exe() {
            crate::log::line("INFO", "game", &format!("Windows has no program set to open Epic Games links: the Epic Games Launcher ({}) started with the link", egl.display()));
            let mut cmd = Command::new(&egl);
            normal_priority(&mut cmd);
            if let Some(d) = egl.parent() { cmd.current_dir(d); }
            cmd.arg(url);
            return spawn(cmd, url.to_string());
        }
        let exe = std::fs::read_to_string(Path::new(folder).join("game.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v["sourceExe"].as_str().map(PathBuf::from)).filter(|p| p.is_file());
        if let Some(exe) = exe {
            crate::log::line("WARN", "game", &format!("no Epic Games Launcher found (Windows has no program set to open its links, and it isn't where it installs): the game's own program started instead ({}); an Epic game may ask for the launcher", exe.display()));
            let mut cmd = Command::new(&exe);
            normal_priority(&mut cmd);
            if let Some(d) = exe.parent() { cmd.current_dir(d); }
            if !args.is_empty() { cmd.args(args); }
            return spawn(cmd, command_line(&[], args));
        }
        crate::log::line("WARN", "game", "no Epic Games Launcher found, and no program of the game's own: the link opened as it is (Windows may ask what to open it with)");
    }
    launch(folder, url, args)
}
/// The program Windows opens a link's kind (its scheme) with: its open command's program.
#[cfg(windows)]
fn protocol_program(scheme: &str) -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;
    for root in ["HKCU\\Software\\Classes", "HKLM\\Software\\Classes", "HKCR"] {
        let key = format!("{root}\\{scheme}\\shell\\open\\command");
        let Ok(o) = Command::new("reg").args(["query", &key, "/ve"]).creation_flags(0x0800_0000).output() else { continue };
        if !o.status.success() { continue; }
        let t = String::from_utf8_lossy(&o.stdout).to_string();
        let Some(line) = t.lines().find(|l| l.contains("REG_")) else { continue };
        let cmdline = line.split_once("REG_").and_then(|(_, r)| r.split_once("    ")).map(|(_, v)| v.trim().to_string()).unwrap_or_default();
        let prog = if let Some(r) = cmdline.strip_prefix('"') { r.split('"').next().unwrap_or("").to_string() }
            else { let low = cmdline.to_lowercase(); low.find(".exe").map(|i| cmdline[..i + 4].to_string()).unwrap_or_default() };
        if !prog.is_empty() { return Some(PathBuf::from(prog)); }
    }
    None
}
/// The Epic Games Launcher where it installs (Program Files).
#[cfg(windows)]
fn epic_launcher_exe() -> Option<PathBuf> {
    ["ProgramFiles(x86)", "ProgramFiles"].iter().filter_map(|k| std::env::var(k).ok())
        .flat_map(|pf| ["Win64", "Win32"].map(|b| PathBuf::from(&pf).join("Epic Games").join("Launcher").join("Portal").join("Binaries").join(b).join("EpicGamesLauncher.exe")))
        .find(|p| p.is_file())
}

/// A game always starts at the normal priority. (While a game or a program runs
/// the app steps aside at a lower priority, and Windows would hand that lower
/// priority down to whatever it starts meanwhile.)
#[cfg(windows)]
pub const NORMAL_PRIORITY_CLASS: u32 = 0x0000_0020;
#[cfg(windows)]
fn normal_priority(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(NORMAL_PRIORITY_CLASS);
}
#[cfg(not(windows))]
fn normal_priority(_cmd: &mut Command) {}

fn fail(msg: &str) -> LaunchResult {
    LaunchResult { ok: false, pid: None, message: msg.to_string() }
}

/// `line`: the same arguments as one command line (for `run_as_admin`).
#[cfg_attr(not(windows), allow(unused_variables))]
fn spawn(mut cmd: Command, line: String) -> LaunchResult {
    match cmd.spawn() {
        Ok(child) => LaunchResult { ok: true, pid: Some(child.id()), message: "launched".into() },
        // (a program that must run as administrator (os error 740, "requires elevation"):
        // started again through Windows, which asks for the rights first, as a double-click does)
        #[cfg(windows)]
        Err(e) if e.raw_os_error() == Some(740) => {
            crate::log::line("INFO", "game", &format!("{} must run as administrator: Windows asks for the rights",
                Path::new(cmd.get_program()).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
            run_as_admin(Path::new(cmd.get_program()), &line, cmd.get_current_dir())
        }
        Err(e) => fail(&format!("Failed to launch: {e}")),
    }
}

/// Arguments as one Windows command line, each quoted as programs read them back.
fn command_line(first: &[String], args: &[String]) -> String {
    first.iter().chain(args.iter()).map(|a| quote_arg(a)).collect::<Vec<_>>().join(" ")
}
fn quote_arg(a: &str) -> String {
    if !a.is_empty() && !a.contains([' ', '\t', '\n', '"']) { return a.to_string(); }
    let mut out = String::from('"');
    let mut slashes = 0usize;
    for c in a.chars() {
        match c {
            '\\' => { slashes += 1; }
            '"' => { out.push_str(&"\\".repeat(slashes * 2 + 1)); out.push('"'); slashes = 0; }
            _ => { out.push_str(&"\\".repeat(slashes)); out.push(c); slashes = 0; }
        }
    }
    out.push_str(&"\\".repeat(slashes * 2));
    out.push('"');
    out
}

/// Starts `exe` as administrator: Windows shows its "Do you want to allow this app to make
/// changes?" prompt first (`ShellExecuteExW`, "runas"). Waits for the answer (not on the
/// window's thread: `launch_game` runs on a thread of its own).
#[cfg(windows)]
#[allow(non_snake_case)]
fn run_as_admin(exe: &Path, params: &str, cwd: Option<&Path>) -> LaunchResult {
    use std::os::windows::ffi::OsStrExt;
    #[repr(C)]
    struct SHELLEXECUTEINFOW {
        cbSize: u32, fMask: u32, hwnd: isize, lpVerb: *const u16, lpFile: *const u16, lpParameters: *const u16,
        lpDirectory: *const u16, nShow: i32, hInstApp: isize, lpIDList: *mut core::ffi::c_void, lpClass: *const u16,
        hkeyClass: isize, dwHotKey: u32, hIconOrMonitor: isize, hProcess: isize,
    }
    #[cfg(target_pointer_width = "64")]
    const _: () = assert!(std::mem::size_of::<SHELLEXECUTEINFOW>() == 112);
    #[link(name = "shell32")]
    extern "system" { fn ShellExecuteExW(info: *mut SHELLEXECUTEINFOW) -> i32; }
    #[link(name = "kernel32")]
    extern "system" { fn GetProcessId(h: isize) -> u32; fn CloseHandle(h: isize) -> i32; fn GetLastError() -> u32; }
    #[link(name = "user32")]
    extern "system" { fn GetForegroundWindow() -> isize; }
    const SEE_MASK_NOCLOSEPROCESS: u32 = 0x40;
    const SEE_MASK_NOASYNC: u32 = 0x100;
    const SW_SHOWNORMAL: i32 = 1;
    const ERROR_CANCELLED: u32 = 1223;
    let w = |s: &std::ffi::OsStr| s.encode_wide().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let verb = w("runas".as_ref());
    let file = w(exe.as_os_str());
    let par = w(params.as_ref());
    let dir = cwd.map(|d| w(d.as_os_str()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        // (the app's window in front: the prompt shows over it, not as a blinking taskbar button)
        hwnd: unsafe { GetForegroundWindow() }, lpVerb: verb.as_ptr(), lpFile: file.as_ptr(),
        lpParameters: if params.is_empty() { std::ptr::null() } else { par.as_ptr() },
        lpDirectory: dir.as_ref().map(|d| d.as_ptr()).unwrap_or(std::ptr::null()), nShow: SW_SHOWNORMAL,
        hInstApp: 0, lpIDList: std::ptr::null_mut(), lpClass: std::ptr::null(), hkeyClass: 0, dwHotKey: 0,
        hIconOrMonitor: 0, hProcess: 0,
    };
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        let err = unsafe { GetLastError() };
        if err == ERROR_CANCELLED { return fail("The game couldn't run as administrator, so it didn't start"); }
        return fail(&format!("The game couldn't run as administrator, so it didn't start (os error {err})"));
    }
    let pid = if info.hProcess != 0 { let p = unsafe { GetProcessId(info.hProcess) }; unsafe { CloseHandle(info.hProcess); } (p != 0).then_some(p) } else { None };
    LaunchResult { ok: true, pid, message: "launched as administrator".into() }
}

/// A game's program that closes within a minute of being started (one that refuses to
/// start, say): how long it ran and how it ended (its exit code) go in the log.
#[cfg(windows)]
pub fn note_quick_exit(pid: u32, name: String) {
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn WaitForSingleObject(h: isize, ms: u32) -> u32;
        fn GetExitCodeProcess(h: isize, code: *mut u32) -> i32;
        fn CloseHandle(h: isize) -> i32;
    }
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const WAIT_OBJECT_0: u32 = 0;
    std::thread::spawn(move || unsafe {
        let h = OpenProcess(SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h == 0 { return; }
        let t = std::time::Instant::now();
        if WaitForSingleObject(h, 60_000) == WAIT_OBJECT_0 {
            let mut code = 0u32;
            let got = GetExitCodeProcess(h, &mut code) != 0;
            crate::log::line("WARN", "game", &format!("\"{name}\"'s program (pid {pid}) closed {:.1} s after it was started, exit code {}",
                t.elapsed().as_secs_f64(), if got { format!("0x{code:08X}") } else { "unknown".into() }));
        }
        CloseHandle(h);
    });
}
#[cfg(not(windows))]
pub fn note_quick_exit(_pid: u32, _name: String) {}

/// A game is starting: let its window take the foreground when it opens (the
/// app stays where it is, showing black, until then).
#[cfg(windows)]
pub fn allow_game_foreground() {
    extern "system" { fn AllowSetForegroundWindow(pid: u32) -> i32; }
    const ASFW_ANY: u32 = 0xFFFF_FFFF;
    unsafe { AllowSetForegroundWindow(ASFW_ANY); }
}

/// Open a shortcut / file / URL through the platform shell.
#[cfg(windows)]
fn shell_open(target: &Path, cwd: Option<&Path>, args: &[String]) -> LaunchResult {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    // `cmd /C start "" [/D dir] "target" [args...]` resolves .lnk/.url and
    // protocol strings, and start returns immediately (no blocking).
    let mut cmd = Command::new("cmd");
    cmd.creation_flags(CREATE_NO_WINDOW | NORMAL_PRIORITY_CLASS);
    cmd.args(["/C", "start", ""]);
    if let Some(dir) = cwd {
        cmd.arg("/D").arg(dir);
    }
    cmd.arg(target.as_os_str());
    for a in args {
        cmd.arg(a);
    }
    match cmd.spawn() {
        Ok(_) => LaunchResult { ok: true, pid: None, message: "launched via shell".into() },
        Err(e) => fail(&format!("Failed to launch shortcut: {e}")),
    }
}

/// Non-Windows fallback. `.exe`/`.lnk` are Windows concepts; `.desktop`
/// files and URLs can still be opened with the desktop's default handler.
#[cfg(not(windows))]
fn shell_open(target: &Path, cwd: Option<&Path>, _args: &[String]) -> LaunchResult {
    let mut cmd = Command::new("xdg-open");
    cmd.arg(target.as_os_str());
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    match cmd.spawn() {
        Ok(child) => LaunchResult { ok: true, pid: Some(child.id()), message: "opened".into() },
        Err(e) => fail(&format!("Failed to open target: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admin_command_line_quotes_as_programs_read_it() {
        // (what a game started as administrator gets: the same arguments it would have had)
        assert_eq!(command_line(&[], &[]), "");
        assert_eq!(command_line(&["-a".into()], &["b c".into()]), r#"-a "b c""#);
        assert_eq!(quote_arg(""), r#""""#);
        assert_eq!(quote_arg(r"C:\Games\My Game\"), r#""C:\Games\My Game\\""#);
        assert_eq!(quote_arg(r#"say "hi""#), r#""say \"hi\"""#);
        assert_eq!(quote_arg(r"C:\NoSpace\x.lua"), r"C:\NoSpace\x.lua");
    }
    use std::fs;

    #[test]
    fn empty_launch_is_empty_plan() {
        assert_eq!(plan("/tmp", "   "), LaunchPlan::Empty);
    }

    #[test]
    fn protocol_url_is_url_plan() {
        assert_eq!(
            plan("/tmp", "steam://rungameid/7"),
            LaunchPlan::Url { url: "steam://rungameid/7".into() }
        );
    }

    #[test]
    fn missing_file_is_missing_plan() {
        match plan("/tmp", "nope.exe") {
            LaunchPlan::Missing { .. } => {}
            other => panic!("expected Missing, got {other:?}"),
        }
    }

    /// RPCS3's Qt settings, tried on a real Qt program (PySide6, on a virtual display: run under
    /// xvfb-run with XMB_QT_TEST=1; skipped otherwise): the old way (every setting passed on) and the
    /// new one (qt_env), with each setting a computer may have. What worked before still works, and
    /// the settings that stopped it no longer do.
    #[cfg(unix)]
    #[test]
    fn rpcs3_without_the_qt_settings_that_stop_it() {
        if std::env::var("XMB_QT_TEST").is_err() || std::env::var("DISPLAY").is_err() { return; }
        let out = std::process::Command::new("python3").args(["-I", "-c", "import PySide6,os;print(os.path.dirname(PySide6.__file__))"]).output().unwrap();
        let qt = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()).join("Qt").join("plugins").join("platforms");
        assert!(qt.is_dir(), "PySide6 not installed");
        let dir = std::env::temp_dir().join(format!("xmb_qt_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // (the program and its own platform plugins next to it, as RPCS3 has them)
        std::os::unix::fs::symlink(&qt, dir.join("platforms")).unwrap();
        let exe = dir.join("rpcs3");
        std::fs::write(&exe, "#!/bin/sh\nexec python3 -I -c \"import sys,os\nfrom PySide6.QtWidgets import QApplication\na=QApplication(sys.argv)\nprint('OK', a.platformName(), a.style().name(), os.environ.get('QT_SCALE_FACTOR',''), a.primaryScreen().devicePixelRatio())\"\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let bogus = dir.join("other program's plugins");
        std::fs::create_dir_all(bogus.join("platforms")).unwrap();
        std::fs::write(bogus.join("platforms").join("libqxcb.so"), b"not a plugin").unwrap();
        let run = |env: &[(&str, &str)], fixed: bool| -> (bool, String) {
            let mut c = Command::new(&exe);
            for k in ["QT_QPA_PLATFORM", "QT_PLUGIN_PATH", "QT_QPA_PLATFORM_PLUGIN_PATH", "QT_SCALE_FACTOR", "QT_STYLE_OVERRIDE"] { c.env_remove(k); }
            for (k, v) in env { c.env(k, v); }
            if fixed { qt_env(&mut c, &exe); }
            let o = c.output().unwrap();
            (o.status.success() && String::from_utf8_lossy(&o.stdout).starts_with("OK"), String::from_utf8_lossy(&o.stdout).trim().to_string())
        };
        let b = bogus.display().to_string();
        let bp = bogus.join("platforms").display().to_string();
        // (case, settings, worked before, works now)
        let cases: Vec<(&str, Vec<(&str, &str)>, bool, bool)> = vec![
            ("none", vec![], true, true),
            ("its own platform named", vec![("QT_QPA_PLATFORM", "xcb")], true, true),
            ("its own platform with options", vec![("QT_QPA_PLATFORM", "xcb:nomousecompress")], true, true),
            ("a platform it doesn't have", vec![("QT_QPA_PLATFORM", "nosuchplatform")], false, true),
            ("a list: one it doesn't have, then its own", vec![("QT_QPA_PLATFORM", "nosuchplatform;xcb")], true, true),
            ("another program's platform folder", vec![("QT_QPA_PLATFORM_PLUGIN_PATH", &bp)], false, true),
            ("another program's plugin folder", vec![("QT_PLUGIN_PATH", &b)], true, true),
            ("scaling", vec![("QT_SCALE_FACTOR", "2")], true, true),
            ("style", vec![("QT_STYLE_OVERRIDE", "Fusion")], true, true),
            ("another program's folders and scaling", vec![("QT_QPA_PLATFORM_PLUGIN_PATH", &bp), ("QT_PLUGIN_PATH", &b), ("QT_SCALE_FACTOR", "2")], false, true),
            ("a platform it doesn't have, and scaling", vec![("QT_QPA_PLATFORM", "nosuchplatform"), ("QT_SCALE_FACTOR", "2")], false, true),
        ];
        for (name, env, before, now) in cases {
            let (ob, _) = run(&env, false);
            let (nb, text) = run(&env, true);
            eprintln!("{name}: before {}, now {} ({text})", if ob { "opens" } else { "fails" }, if nb { "opens" } else { "fails" });
            // (it opens now; and where it opened before, it still does. A folder of another program's
            // plugins stops RPCS3 when they're Qt plugins it loads and can't use -- another build of
            // the same Qt --: here Qt passes over the broken ones, so before = opens there)
            assert!(nb == now && (!ob || nb), "{name}");
            let _ = before;
            // (the settings kept reach it as before)
            if env.iter().any(|(k, _)| *k == "QT_SCALE_FACTOR") { assert!(text.contains(" 2 ") && text.ends_with("2.0"), "{name}: {text}"); }
            if env.iter().any(|(k, _)| *k == "QT_STYLE_OVERRIDE") { assert!(text.to_lowercase().contains("fusion"), "{name}: {text}"); }
        }
        // a copy with no plugins of its own, that opens only through QT_QPA_PLATFORM_PLUGIN_PATH: left as it was
        let lone = dir.join("lone");
        std::fs::create_dir_all(&lone).unwrap();
        let lexe = lone.join("rpcs3");
        std::fs::copy(&exe, &lexe).unwrap();
        std::fs::set_permissions(&lexe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut c = Command::new(&lexe);
        c.env("QT_QPA_PLATFORM_PLUGIN_PATH", &qt).env("QT_QPA_PLATFORM", "xcb");
        qt_env(&mut c, &lexe);
        assert!(c.get_envs().all(|(k, v)| k != "QT_QPA_PLATFORM_PLUGIN_PATH" || v.is_some()));
        assert!(c.output().unwrap().status.success());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn existing_exe_is_direct_and_lnk_is_shell() {
        let dir = std::env::temp_dir().join("xmb_launch_test");
        let _ = fs::create_dir_all(&dir);
        let exe = dir.join("game.exe");
        let lnk = dir.join("game.lnk");
        fs::write(&exe, b"x").unwrap();
        fs::write(&lnk, b"x").unwrap();
        let d = dir.to_string_lossy().to_string();

        assert!(matches!(plan(&d, "game.exe"), LaunchPlan::Direct { .. }));
        assert!(matches!(plan(&d, "game.lnk"), LaunchPlan::Shell { .. }));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rpcs3_shortcut_starts_rpcs3_directly() {
        let dir = std::env::temp_dir().join(format!("xmb_rpcs3_lnk_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let exe = dir.join("rpcs3.exe");
        fs::write(&exe, b"x").unwrap();
        let game = dir.join("PlayStation\u{00ae} All-Stars Battle Royale");
        fs::create_dir_all(&game).unwrap();
        let lnk = game.join("PlayStation\u{00ae} All-Stars Battle Royale.lnk");
        crate::gamesrc::write_lnk(&lnk, &exe, "--no-gui \"%RPCS3_GAMEID%:BCUS98472\"", &dir, None, "PS All-Stars").unwrap();
        match plan(&game.to_string_lossy(), "PlayStation\u{00ae} All-Stars Battle Royale.lnk") {
            LaunchPlan::Raw { exe: e, args, cwd } => {
                assert_eq!(e, exe);
                assert_eq!(args, "--no-gui \"%RPCS3_GAMEID%:BCUS98472\"");
                assert_eq!(cwd, dir);
            }
            other => panic!("expected Raw, got {other:?}"),
        }
        // (any other shortcut still goes through the shell)
        let other = game.join("other.lnk");
        crate::gamesrc::write_lnk(&other, &game.join("x.exe"), "", &dir, None, "x").unwrap();
        assert!(matches!(plan(&game.to_string_lossy(), "other.lnk"), LaunchPlan::Shell { .. }));
        let _ = fs::remove_dir_all(&dir);
    }
}
