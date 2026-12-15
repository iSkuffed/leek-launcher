//! Reaching the host from inside Flatpak, where the launch scripts, Proton and
//! the game run. Outside Flatpak this is plain `std`.

#[cfg(not(windows))]
use std::{collections::HashMap, sync::Mutex, thread, time::Duration};
use std::{path::Path, process::Command, sync::LazyLock};

static FLATPAK: LazyLock<bool> = LazyLock::new(|| Path::new("/.flatpak-info").exists());

pub fn in_flatpak() -> bool {
    *FLATPAK
}

/// `program` on the host, with `env` added to its environment. Arguments added
/// to what this returns go to `program`.
pub fn command(program: &str, env: &[(String, String)]) -> Command {
    if !in_flatpak() {
        let mut command = Command::new(program);
        command.envs(env.iter().map(|(k, v)| (k, v)));
        return command;
    }
    let mut command = Command::new("flatpak-spawn");
    // the sandbox's working folder may not be there on the host
    let home = crate::config::home();
    command
        .arg("--host")
        .arg(format!("--directory={}", home.display()))
        .args(env.iter().map(|(k, v)| format!("--env={k}={v}")))
        .arg(program);
    command
}

/// Opens a file or a web page with the program the system picks for it.
pub fn open(what: impl AsRef<std::ffi::OsStr>) -> std::io::Result<()> {
    let mut command = Command::new(if cfg!(windows) {
        "rundll32"
    } else {
        "xdg-open"
    });
    if cfg!(windows) {
        command.arg("url.dll,FileProtocolHandler");
    }
    command.arg(what).spawn().map(drop)
}

/// The names of the graphics adapters, in lower case, one to a line. Only
/// Windows is asked; Linux reads `/sys`.
#[cfg(not(windows))]
pub fn gpu_names() -> &'static str {
    ""
}

#[cfg(windows)]
pub fn gpu_names() -> &'static str {
    static NAMES: LazyLock<String> =
        LazyLock::new(|| gpu_list().into_iter().map(|n| n.to_lowercase() + "\n").collect());
    &NAMES
}

/// The names of the graphics adapters as Windows spells them.
#[cfg(windows)]
pub fn gpu_list() -> Vec<String> {
    use windows_sys::Win32::Graphics::Gdi::{DISPLAY_DEVICEW, EnumDisplayDevicesW};
    let mut names = Vec::new();
    // SAFETY: the struct is plain data with its size set, as the call asks
    unsafe {
        let mut device: DISPLAY_DEVICEW = std::mem::zeroed();
        device.cb = size_of::<DISPLAY_DEVICEW>() as u32;
        let mut n = 0;
        while EnumDisplayDevicesW(std::ptr::null(), n, &mut device, 0) != 0 {
            let name = device.DeviceString.split(|&c| c == 0).next().unwrap_or(&[]);
            names.push(String::from_utf16_lossy(name));
            n += 1;
        }
    }
    names
}

/// Whether `test` matches the name of any running process.
#[cfg(windows)]
pub fn any_process(test: impl Fn(&[u8]) -> bool) -> bool {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
    };
    // SAFETY: the snapshot is checked and closed, and the entry is plain data
    // with its size set, as the calls ask
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if all == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut found = false;
        let mut more = Process32FirstW(all, &mut entry);
        while more != 0 && !found {
            let name = entry.szExeFile.split(|&c| c == 0).next().unwrap_or(&[]);
            found = test(String::from_utf16_lossy(name).as_bytes());
            more = Process32NextW(all, &mut entry);
        }
        CloseHandle(all);
        found
    }
}

/// Whether `test` matches the command line (arguments ending in NUL) of any
/// process on the host. In Flatpak the answer can be a second old.
#[cfg(not(windows))]
pub fn any_process(test: impl Fn(&[u8]) -> bool) -> bool {
    if in_flatpak() {
        return HOST_PROCESSES
            .lock()
            .is_ok_and(|seen| seen.split(|&b| b == b'\n').any(test));
    }
    let Ok(processes) = std::fs::read_dir("/proc") else {
        return false;
    };
    processes
        .filter_map(Result::ok)
        .any(|entry| std::fs::read(entry.path().join("cmdline")).is_ok_and(|line| test(&line)))
}

/// Every host process's command line, one to a line, looked up again each
/// second from the first ask on: a look takes some 30 ms, too long to make the
/// window wait for.
#[cfg(not(windows))]
static HOST_PROCESSES: LazyLock<Mutex<Vec<u8>>> = LazyLock::new(|| {
    thread::spawn(|| {
        loop {
            thread::sleep(Duration::from_secs(1));
            let now = host_processes();
            if let Ok(mut seen) = HOST_PROCESSES.lock() {
                *seen = now;
            }
        }
    });
    Mutex::new(host_processes())
});

/// The sandbox's `/proc` holds only the sandbox. `grep` ends each file's text
/// with a newline, which keeps the processes apart.
#[cfg(not(windows))]
fn host_processes() -> Vec<u8> {
    command("sh", &[])
        .args(["-c", "exec grep -ahs '' /proc/[0-9]*/cmdline"])
        .output()
        .map(|out| out.stdout)
        .unwrap_or_default()
}

/// Whether the host has `name` on its `PATH`. Asked once per name, since the
/// pages ask on every frame.
#[cfg(not(windows))]
pub(crate) fn host_has(name: &str) -> bool {
    static SEEN: LazyLock<Mutex<HashMap<String, bool>>> = LazyLock::new(Mutex::default);
    let Ok(mut seen) = SEEN.lock() else {
        return false;
    };
    *seen.entry(name.to_owned()).or_insert_with(|| {
        command("sh", &[])
            .args(["-c", "command -v \"$0\" >/dev/null", name])
            .status()
            .is_ok_and(|status| status.success())
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_host_command_gets_the_env_and_is_seen_running() {
        let marker = format!("leek-host-test-{}", std::process::id());
        let has_marker = |line: &[u8]| line.split(|&b| b == 0).any(|a| a == marker.as_bytes());
        assert!(!any_process(has_marker));
        let env = [("LEEK_TEST".to_owned(), "two words".to_owned())];
        let mut child = command("sh", &env)
            .args(["-c", "echo \"$LEEK_TEST\"; sleep 3; :", &marker])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        // longer than the Flatpak's look is ever behind
        thread::sleep(Duration::from_millis(1800));
        assert!(any_process(has_marker));
        let mut out = String::new();
        std::io::Read::read_to_string(child.stdout.as_mut().unwrap(), &mut out).unwrap();
        assert!(child.wait().unwrap().success());
        assert_eq!(out, "two words\n");
        assert!(host_has("sh"));
        assert!(!host_has("no-such-program-here"));
    }
}
