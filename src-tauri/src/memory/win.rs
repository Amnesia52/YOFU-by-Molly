#![cfg(windows)]

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, LUID};
use windows::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows::Win32::System::Memory::{
    VirtualProtectEx, VirtualQueryEx, MEMORY_BASIC_INFORMATION, MEM_COMMIT, MEM_PRIVATE,
    PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_READONLY,
    PAGE_READWRITE, PAGE_WRITECOPY, PAGE_PROTECTION_FLAGS,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_CREATE_THREAD,
    PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_OPERATION,
    PROCESS_VM_READ, PROCESS_VM_WRITE,
};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED,
    TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};

#[derive(Clone, Copy)]
pub struct Region {
    pub base: u64,
    pub size: usize,
    pub private: bool,
}

pub struct ProcessHandle {
    pub handle: HANDLE,
    pub pid: u32,
}

unsafe impl Send for ProcessHandle {}
unsafe impl Sync for ProcessHandle {}

/// Как CE: пытаемся включить SeDebugPrivilege для доступа к чужим процессам.
pub fn enable_debug_privilege() {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        )
        .is_err()
        {
            return;
        }
        let mut luid = LUID::default();
        let name: Vec<u16> = "SeDebugPrivilege\0".encode_utf16().collect();
        if LookupPrivilegeValueW(PCWSTR::null(), PCWSTR(name.as_ptr()), &mut luid).is_err() {
            let _ = CloseHandle(token);
            return;
        }
        let mut tp = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: luid,
                Attributes: SE_PRIVILEGE_ENABLED,
            }],
        };
        let _ = AdjustTokenPrivileges(token, false, Some(&mut tp), 0, None, None);
        let _ = CloseHandle(token);
    }
}

impl ProcessHandle {
    pub fn open(pid: u32) -> Result<Self, String> {
        enable_debug_privilege();
        let access = PROCESS_CREATE_THREAD
            | PROCESS_VM_READ
            | PROCESS_VM_WRITE
            | PROCESS_VM_OPERATION
            | PROCESS_QUERY_INFORMATION;
        let handle = unsafe { OpenProcess(access, false, pid) }.or_else(|_| unsafe {
            OpenProcess(
                PROCESS_VM_READ | PROCESS_VM_WRITE | PROCESS_VM_OPERATION | PROCESS_QUERY_LIMITED_INFORMATION,
                false,
                pid,
            )
        }).or_else(|_| unsafe {
            // хотя бы чтение
            OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
        })
        .map_err(|e| {
            format!(
                "OpenProcess({pid}): {e}. Запустите YOFU от имени администратора."
            )
        })?;
        Ok(Self { handle, pid })
    }

    /// Запись полей: только хендл с VM_WRITE и VM_OPERATION, без отката на «только чтение».
    pub fn open_vm_write(pid: u32) -> Result<Self, String> {
        enable_debug_privilege();
        let write_access = PROCESS_VM_READ | PROCESS_VM_WRITE | PROCESS_VM_OPERATION;
        let full = write_access | PROCESS_QUERY_INFORMATION;
        let limited = write_access | PROCESS_QUERY_LIMITED_INFORMATION;
        let opened = unsafe { OpenProcess(full, false, pid) }
            .or_else(|_| unsafe { OpenProcess(limited, false, pid) });
        match opened {
            Ok(handle) => Ok(Self { handle, pid }),
            Err(e) => Err(format!(
                "OpenProcess(PROCESS_VM_READ|PROCESS_VM_WRITE|PROCESS_VM_OPERATION) pid={pid} отклонён: {} (GetLastError={})",
                e.message(),
                win32_code(&e)
            )),
        }
    }

    /// Как CE: по умолчанию только Writable (и COW), private раньше image.
    pub fn regions(&self, writable_only: bool) -> Result<Vec<Region>, String> {
        let mut out = Vec::new();
        let mut addr: usize = 0;
        // Не тащим гигантские регионы целиком в одном куске — дробим логически до 8MB
        const MAX_REGION: usize = 8 * 1024 * 1024;
        loop {
            let mut mbi = MEMORY_BASIC_INFORMATION::default();
            let ok = unsafe {
                VirtualQueryEx(
                    self.handle,
                    Some(addr as *const _),
                    &mut mbi,
                    std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            };
            if ok == 0 {
                break;
            }
            let size = mbi.RegionSize;
            if size == 0 {
                break;
            }
            let ok_prot = if writable_only {
                is_writable(mbi.Protect)
            } else {
                is_readable(mbi.Protect)
            };
            if mbi.State == MEM_COMMIT && ok_prot && size >= 4 {
                let private = mbi.Type == MEM_PRIVATE;
                // совсем огромные mapped куски режем (не пропускаем целиком — режем на чанки ниже)
                let base = mbi.BaseAddress as u64;
                let mut left = size;
                let mut off = 0usize;
                while left > 0 {
                    let chunk = left.min(MAX_REGION);
                    out.push(Region {
                        base: base + off as u64,
                        size: chunk,
                        private,
                    });
                    off += chunk;
                    left -= chunk;
                }
            }
            let next = (mbi.BaseAddress as usize).saturating_add(size);
            if next <= addr {
                break;
            }
            addr = next;
        }
        out.sort_by_key(|r| !r.private);
        Ok(out)
    }

    pub fn read(&self, addr: u64, buf: &mut [u8]) -> Result<usize, String> {
        let mut read = 0usize;
        let ok = unsafe {
            ReadProcessMemory(
                self.handle,
                addr as *const _,
                buf.as_mut_ptr() as *mut _,
                buf.len(),
                Some(&mut read),
            )
        };
        if ok.is_err() && read == 0 {
            return Err(format!("ReadProcessMemory @ 0x{addr:X}"));
        }
        Ok(read)
    }

    pub fn write(&self, addr: u64, buf: &[u8]) -> Result<(), String> {
        // Всегда снимаем защиту на время записи (как CE) — иначе часть игр «не принимает» правку
        let mut old = PAGE_PROTECTION_FLAGS(0);
        let protected = unsafe {
            VirtualProtectEx(
                self.handle,
                addr as *const _,
                buf.len(),
                PAGE_EXECUTE_READWRITE,
                &mut old,
            )
        }
        .is_ok();

        let mut result = self.write_raw(addr, buf);
        if result.is_err() {
            // повтор после короткой паузы
            std::thread::sleep(std::time::Duration::from_millis(2));
            result = self.write_raw(addr, buf);
        }

        if protected {
            let mut tmp = PAGE_PROTECTION_FLAGS(0);
            let _ = unsafe { VirtualProtectEx(self.handle, addr as *const _, buf.len(), old, &mut tmp) };
        }
        result
    }

    fn write_raw(&self, addr: u64, buf: &[u8]) -> Result<(), String> {
        if buf.is_empty() {
            return Err(format!("WriteProcessMemory @ 0x{addr:X}: пустой буфер"));
        }
        let mut written = 0usize;
        let result = unsafe {
            WriteProcessMemory(
                self.handle,
                addr as *const _,
                buf.as_ptr() as *const _,
                buf.len(),
                Some(&mut written),
            )
        };
        if let Err(e) = result {
            return Err(format!(
                "WriteProcessMemory @ 0x{addr:X} отклонена: {} (GetLastError={})",
                e.message(),
                win32_code(&e)
            ));
        }
        if written != buf.len() {
            let last = unsafe { GetLastError() };
            return Err(format!(
                "WriteProcessMemory @ 0x{addr:X}: записано {written} из {} байт (GetLastError={})",
                buf.len(),
                last.0
            ));
        }
        Ok(())
    }
}

fn win32_code(err: &windows::core::Error) -> u32 {
    let hr = err.code().0 as u32;
    if hr & 0xFFFF_0000 == 0x8007_0000 {
        hr & 0xFFFF
    } else {
        hr
    }
}

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

fn is_readable(protect: PAGE_PROTECTION_FLAGS) -> bool {
    let p = protect.0;
    if p & PAGE_GUARD.0 != 0 {
        return false;
    }
    let access = p & 0xFF;
    access == PAGE_READONLY.0
        || access == PAGE_READWRITE.0
        || access == PAGE_WRITECOPY.0
        || access == PAGE_EXECUTE_READ.0
        || access == PAGE_EXECUTE_READWRITE.0
        || access == PAGE_EXECUTE_WRITECOPY.0
}

/// CE default «Writable»: RW / WC / ERW / EWC (без чистого readonly).
fn is_writable(protect: PAGE_PROTECTION_FLAGS) -> bool {
    let p = protect.0;
    if p & PAGE_GUARD.0 != 0 {
        return false;
    }
    let access = p & 0xFF;
    access == PAGE_READWRITE.0
        || access == PAGE_WRITECOPY.0
        || access == PAGE_EXECUTE_READWRITE.0
        || access == PAGE_EXECUTE_WRITECOPY.0
}
