//! The driver for the charger's USB cable on Windows. Linux has it built in, Windows gets it from Windows Update, but often
//! only offers it among the optional updates. Without it there is no serial port at all.

/// The cable is plugged in, but Windows has no driver for it.
pub fn missing() -> bool {
    system::missing()
}

/// Asks for administrator rights and gets the driver from Windows Update. Takes up to a few minutes.
pub fn install() -> Result<(), String> {
    system::install()
}

/// The part of `install` that has the administrator rights. Gives the exit code of the process.
pub fn install_as_admin() -> i32 {
    system::install_as_admin()
}

#[cfg(not(windows))]
mod system {
    pub fn missing() -> bool {
        false
    }
    pub fn install() -> Result<(), String> {
        Err("only needed on Windows".into())
    }
    pub fn install_as_admin() -> i32 {
        1
    }
}

#[cfg(windows)]
mod system {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation as cm;
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
    use windows_sys::Win32::UI::Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};

    /// Exit codes of our own; everything else is the error of Windows Update.
    const NOT_OFFERED: u32 = 2;

    /// Windows Update only offers drivers for what is plugged in. Its other offers are left alone.
    const SCRIPT: &str = r"
$ErrorActionPreference = 'Stop'
try {
  $session = New-Object -ComObject Microsoft.Update.Session
  $search = $session.CreateUpdateSearcher()
  $search.ServerSelection = 2
  $all = $search.Search('IsInstalled=0 and Type=''Driver''').Updates
  $it = @($all | Where-Object { $_.DriverHardwareID -like 'USB\VID_10C4&PID_EA60*' } | Sort-Object DriverVerDate -Descending)[0]
  if (-not $it) { exit 2 }
  if (-not $it.EulaAccepted) { $it.AcceptEula() }
  $list = New-Object -ComObject Microsoft.Update.UpdateColl
  $null = $list.Add($it)
  $get = $session.CreateUpdateDownloader()
  $get.Updates = $list
  $r = $get.Download()
  if ($r.ResultCode -ne 2) { exit $r.GetUpdateResult(0).HResult }
  $put = $session.CreateUpdateInstaller()
  $put.Updates = $list
  $r = $put.Install()
  if ($r.ResultCode -ne 2) { exit $r.GetUpdateResult(0).HResult }
  exit 0
} catch {
  $e = $_.Exception
  while ($e.InnerException) { $e = $e.InnerException }
  exit $e.HResult
}";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    pub fn missing() -> bool {
        let filter = wide(r"USB\VID_10C4&PID_EA60");
        let flags = cm::CM_GETIDLIST_FILTER_ENUMERATOR | cm::CM_GETIDLIST_FILTER_PRESENT;
        let mut len = 0;
        // SAFETY: the pointers are valid for the calls, and `len` is the size of the buffer
        let list = unsafe {
            if cm::CM_Get_Device_ID_List_SizeW(&mut len, filter.as_ptr(), flags) != cm::CR_SUCCESS {
                return false;
            }
            let mut list = vec![0u16; len as usize];
            if cm::CM_Get_Device_ID_ListW(filter.as_ptr(), list.as_mut_ptr(), len, flags) != cm::CR_SUCCESS {
                return false;
            }
            list
        };
        list.split(|c| *c == 0).filter(|id| !id.is_empty()).any(|id| {
            let id: Vec<u16> = id.iter().copied().chain([0]).collect();
            let (mut device, mut size) = (0, 0);
            // SAFETY: as above; without a buffer it only says whether there is a value
            unsafe {
                cm::CM_Locate_DevNodeW(&mut device, id.as_ptr(), cm::CM_LOCATE_DEVNODE_NORMAL) == cm::CR_SUCCESS
                    && cm::CM_Get_DevNode_Registry_PropertyW(device, cm::CM_DRP_SERVICE, null_mut(), null_mut(), &mut size, 0)
                        == cm::CR_NO_SUCH_VALUE
            }
        })
    }

    pub fn install() -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let (verb, file, arguments) = (wide("runas"), wide(&exe.to_string_lossy()), wide("--driver-as-admin"));
        // SAFETY: a plain C struct, for which zeros are valid
        let mut x: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
        x.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        x.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        x.lpVerb = verb.as_ptr();
        x.lpFile = file.as_ptr();
        x.lpParameters = arguments.as_ptr();
        x.lpDirectory = null();
        let mut code = 1;
        // SAFETY: the strings outlive the call, and the handle is closed once
        unsafe {
            if ShellExecuteExW(&mut x) == 0 {
                let e = std::io::Error::last_os_error();
                return Err(if e.raw_os_error() == Some(ERROR_CANCELLED as i32) {
                    "it needs the permission of an administrator".into()
                } else {
                    e.to_string()
                });
            }
            let done = WaitForSingleObject(x.hProcess, 10 * 60 * 1000) == WAIT_OBJECT_0;
            GetExitCodeProcess(x.hProcess, &mut code);
            CloseHandle(x.hProcess);
            if !done {
                return Err("Windows Update takes too long".into());
            }
        }
        match code {
            0 => Ok(()),
            NOT_OFFERED => Err("Windows Update doesn't offer it".into()),
            e => Err(format!("Windows Update says 0x{e:08X}")),
        }
    }

    pub fn install_as_admin() -> i32 {
        // the full path: with these rights nothing else may be started by mistake
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let mut c = std::process::Command::new(format!(r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe"));
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // no console
        c.args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT]);
        c.status().ok().and_then(|s| s.code()).unwrap_or(1)
    }
}
