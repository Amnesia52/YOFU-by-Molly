//! UnityMonoMemoryBridge — внешнее RPM/WPM к mono-2.0-bdwgc (без инъекции DLL).

use crate::memory::win::ProcessHandle;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, MODULEENTRY32W, TH32CS_SNAPMODULE,
    TH32CS_SNAPMODULE32,
};
use windows::Win32::System::Memory::{
    VirtualAllocEx, VirtualFreeEx, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE,
    PAGE_READWRITE,
};
use windows::Win32::System::Threading::{
    CreateRemoteThread, LPTHREAD_START_ROUTINE, WaitForSingleObject,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldSpec {
    pub namespace: String,
    pub class_name: String,
    pub field_name: String,
    pub field_type: String,
    pub is_static: bool,
    /// TypeDef token из Mono.Cecil (0x0200xxxx). 0 = fallback на mono_class_from_name.
    #[serde(default)]
    pub metadata_token: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedField {
    pub namespace: String,
    pub class_name: String,
    pub field_name: String,
    pub field_type: String,
    pub is_static: bool,
    pub field_offset: i32,
    pub klass: u64,
    pub vtable: u64,
    pub address: u64,
    pub instance_base: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldValueDto {
    pub ok: bool,
    pub address: u64,
    pub field_type: String,
    pub value: serde_json::Value,
    pub message: String,
}

#[derive(Clone)]
struct MonoOffsets {
    domain_assemblies: usize,
    assembly_image: usize,
    assembly_name: usize,
    image_name: usize,
    image_class_cache_table: usize,
    class_name: usize,
    class_namespace: usize,
    class_next_cache: usize,
    class_fields: usize,
    class_field_count: usize,
    class_runtime_info: usize,
    field_name: usize,
    field_offset: usize,
    runtime_info_domain_vtables: usize,
    vtable_data: usize,
    /// MonoObject: первые 8 байт = MonoVTable*
    object_vtable: usize,
}

impl Default for MonoOffsets {
    fn default() -> Self {
        // Базовый набор под Unity mono-2.0-bdwgc x64 (уточняется probe'ом)
        Self {
            domain_assemblies: 0xC8,
            assembly_image: 0x60,
            assembly_name: 0x10,
            image_name: 0x18,
            image_class_cache_table: 0x4D0,
            class_name: 0x48,
            class_namespace: 0x50,
            class_next_cache: 0x108,
            class_fields: 0x98,
            class_field_count: 0x100,
            class_runtime_info: 0xD0,
            field_name: 0x8,
            field_offset: 0x18,
            runtime_info_domain_vtables: 0x8,
            vtable_data: 0x48,
            object_vtable: 0,
        }
    }
}

struct BridgeState {
    pid: u32,
    mono_base: u64,
    mono_size: usize,
    domain: u64,
    image: u64,
    offsets: MonoOffsets,
    mono_class_get: u64,
    mono_class_from_name: u64,
    /// 0, если экспорта нет. Нужен в том же потоке, что и mono_class_*.
    mono_thread_attach: u64,
}

fn norm_namespace(ns: &str) -> String {
    let t = ns.trim().trim_matches('.');
    if t.is_empty() {
        String::new()
    } else {
        t.to_string()
    }
}

fn class_label(ns: &str, name: &str) -> String {
    let ns = norm_namespace(ns);
    if ns.is_empty() {
        name.to_string()
    } else {
        format!("{ns}.{name}")
    }
}

fn state() -> &'static Mutex<Option<BridgeState>> {
    static S: OnceLock<Mutex<Option<BridgeState>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(None))
}

fn read_u64(p: &ProcessHandle, addr: u64) -> Result<u64, String> {
    let mut b = [0u8; 8];
    p.read(addr, &mut b)?;
    Ok(u64::from_le_bytes(b))
}

fn read_i32(p: &ProcessHandle, addr: u64) -> Result<i32, String> {
    let mut b = [0u8; 4];
    p.read(addr, &mut b)?;
    Ok(i32::from_le_bytes(b))
}

fn read_u32(p: &ProcessHandle, addr: u64) -> Result<u32, String> {
    let mut b = [0u8; 4];
    p.read(addr, &mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn read_f32(p: &ProcessHandle, addr: u64) -> Result<f32, String> {
    let mut b = [0u8; 4];
    p.read(addr, &mut b)?;
    Ok(f32::from_le_bytes(b))
}

fn read_f64(p: &ProcessHandle, addr: u64) -> Result<f64, String> {
    let mut b = [0u8; 8];
    p.read(addr, &mut b)?;
    Ok(f64::from_le_bytes(b))
}

fn read_bool(p: &ProcessHandle, addr: u64) -> Result<bool, String> {
    let mut b = [0u8; 1];
    p.read(addr, &mut b)?;
    Ok(b[0] != 0)
}

fn read_cstring(p: &ProcessHandle, addr: u64, max: usize) -> Result<String, String> {
    if addr == 0 {
        return Ok(String::new());
    }
    let mut buf = vec![0u8; max.min(512)];
    let n = p.read(addr, &mut buf)?;
    let end = buf[..n].iter().position(|&c| c == 0).unwrap_or(n);
    Ok(String::from_utf8_lossy(&buf[..end]).to_string())
}

fn looks_ptr(v: u64) -> bool {
    v >= 0x10000 && v < 0x0000_7FFF_FFFF_FFFF
}

/// Модули процесса: (base, size, name_lower)
fn list_modules(pid: u32) -> Result<Vec<(u64, usize, String)>, String> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid)
            .map_err(|e| format!("Module snapshot: {e}"))?;
        let mut entry = MODULEENTRY32W {
            dwSize: std::mem::size_of::<MODULEENTRY32W>() as u32,
            ..Default::default()
        };
        let mut out = Vec::new();
        if Module32FirstW(snap, &mut entry).is_ok() {
            loop {
                let name = String::from_utf16_lossy(
                    &entry.szModule[..entry
                        .szModule
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szModule.len())],
                )
                .to_ascii_lowercase();
                out.push((
                    entry.modBaseAddr as u64,
                    entry.modBaseSize as usize,
                    name,
                ));
                if Module32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        Ok(out)
    }
}

fn find_mono_module(pid: u32) -> Result<(u64, usize, String), String> {
    let mods = list_modules(pid)?;
    for name in [
        "mono-2.0-bdwgc.dll",
        "mono-2.0-sgen.dll",
        "mono.dll",
        "libmonobdwgc-2.0.dll",
    ] {
        if let Some(m) = mods.iter().find(|(_, _, n)| n == name) {
            return Ok((m.0, m.1, m.2.clone()));
        }
    }
    Err("mono-2.0-bdwgc.dll / mono.dll не найден в процессе (нужен Unity Mono x64)".into())
}

/// PE export RVA → VA
fn resolve_export(p: &ProcessHandle, base: u64, name: &str) -> Result<u64, String> {
    let mut dos = [0u8; 0x40];
    p.read(base, &mut dos)?;
    if &dos[0..2] != b"MZ" {
        return Err("mono: не MZ".into());
    }
    let e_lfanew = u32::from_le_bytes(dos[0x3C..0x40].try_into().unwrap()) as u64;
    let mut pe = [0u8; 0x110];
    p.read(base + e_lfanew, &mut pe)?;
    if &pe[0..4] != b"PE\0\0" {
        return Err("mono: не PE".into());
    }
    // Optional header magic
    let magic = u16::from_le_bytes(pe[0x18..0x1A].try_into().unwrap());
    let export_rva = if magic == 0x20B {
        // PE32+
        u32::from_le_bytes(pe[0x88..0x8C].try_into().unwrap()) as u64
    } else {
        u32::from_le_bytes(pe[0x78..0x7C].try_into().unwrap()) as u64
    };
    if export_rva == 0 {
        return Err("mono: нет export directory".into());
    }
    let mut exp = [0u8; 40];
    p.read(base + export_rva, &mut exp)?;
    let n_names = u32::from_le_bytes(exp[24..28].try_into().unwrap()) as u64;
    let addr_of_funcs = u32::from_le_bytes(exp[28..32].try_into().unwrap()) as u64;
    let addr_of_names = u32::from_le_bytes(exp[32..36].try_into().unwrap()) as u64;
    let addr_of_ords = u32::from_le_bytes(exp[36..40].try_into().unwrap()) as u64;

    for i in 0..n_names {
        let mut nrva = [0u8; 4];
        p.read(base + addr_of_names + i * 4, &mut nrva)?;
        let name_rva = u32::from_le_bytes(nrva) as u64;
        let ename = read_cstring(p, base + name_rva, 128)?;
        if ename == name {
            let mut ord = [0u8; 2];
            p.read(base + addr_of_ords + i * 2, &mut ord)?;
            let ordinal = u16::from_le_bytes(ord) as u64;
            let mut frva = [0u8; 4];
            p.read(base + addr_of_funcs + ordinal * 4, &mut frva)?;
            let func_rva = u32::from_le_bytes(frva) as u64;
            return Ok(base + func_rva);
        }
    }
    Err(format!("Экспорт {name} не найден"))
}

/// mono_get_root_domain: ищем `mov rax, [rip+disp32]` → абсолютный адрес глобала → читаем MonoDomain*.
fn resolve_root_domain(p: &ProcessHandle, export_va: u64) -> Result<u64, String> {
    let mut code = [0u8; 64];
    p.read(export_va, &mut code)?;
    // сканируем первые байты на 48 8B 05 xx xx xx xx (mov rax, [rip+rel])
    for i in 0..code.len().saturating_sub(7) {
        if code[i] == 0x48 && code[i + 1] == 0x8B && code[i + 2] == 0x05 {
            let rel = i32::from_le_bytes(code[i + 3..i + 7].try_into().unwrap());
            let rip = export_va + i as u64 + 7;
            let slot = (rip as i64 + rel as i64) as u64;
            let domain = read_u64(p, slot)?;
            if looks_ptr(domain) {
                return Ok(domain);
            }
        }
        // 48 8B 0D — mov rcx, [rip+rel] (редко)
        if code[i] == 0x48 && code[i + 1] == 0x8B && code[i + 2] == 0x0D {
            let rel = i32::from_le_bytes(code[i + 3..i + 7].try_into().unwrap());
            let rip = export_va + i as u64 + 7;
            let slot = (rip as i64 + rel as i64) as u64;
            let domain = read_u64(p, slot)?;
            if looks_ptr(domain) {
                return Ok(domain);
            }
        }
    }
    Err("Не удалось дизассемблировать mono_get_root_domain (mov rax,[rip+…])".into())
}

fn probe_assembly_csharp(p: &ProcessHandle, domain: u64) -> Result<(u64, MonoOffsets), String> {
    let mut off = MonoOffsets::default();
    let domain_offs = [0xC8usize, 0xD0, 0xC0, 0xB8, 0xA0, 0x98, 0x90, 0x88, 0xE0, 0xE8];
    let image_offs = [0x60usize, 0x58, 0x48, 0x68, 0x70, 0x40];
    let name_offs = [0x10usize, 0x0, 0x8, 0x18, 0x20];

    for &da in &domain_offs {
        let list = match read_u64(p, domain + da as u64) {
            Ok(v) if looks_ptr(v) => v,
            _ => continue,
        };
        // GSList walk
        let mut node = list;
        for _ in 0..256 {
            if !looks_ptr(node) {
                break;
            }
            let data = read_u64(p, node)?; // GSList.data
            let next = read_u64(p, node + 8)?;
            if looks_ptr(data) {
                for &io in &image_offs {
                    let image = match read_u64(p, data + io as u64) {
                        Ok(v) if looks_ptr(v) => v,
                        _ => continue,
                    };
                    // имя сборки: image->assembly_name / name
                    for &no in &[0x18usize, 0x10, 0x20, 0x28, 0x30, 0x40] {
                        if let Ok(sptr) = read_u64(p, image + no as u64) {
                            if looks_ptr(sptr) {
                                if let Ok(s) = read_cstring(p, sptr, 64) {
                                    if s == "Assembly-CSharp" || s.eq_ignore_ascii_case("Assembly-CSharp.dll")
                                    {
                                        off.domain_assemblies = da;
                                        off.assembly_image = io;
                                        off.image_name = no;
                                        // assembly name path
                                        for &ano in &name_offs {
                                            if let Ok(ap) = read_u64(p, data + ano as u64) {
                                                if looks_ptr(ap) {
                                                    if let Ok(an) = read_cstring(p, ap, 64) {
                                                        if an.contains("Assembly-CSharp") {
                                                            off.assembly_name = ano;
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        return Ok((image, off));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            node = next;
        }
    }
    Err("Assembly-CSharp не найден в domain_assemblies (проверьте версию Mono)".into())
}

/// x64: RCX = блок.
/// +0x00 result, +0x08 fn, +0x10 arg0, +0x18 arg1, +0x20 arg2,
/// +0x28 mono_thread_attach (0 = пропуск), +0x30 domain.
/// Сначала attach этого потока к домену, затем fn(arg0, arg1, arg2); RAX пишется в result.
const MONO_CALL_STUB: &[u8] = &[
    0x53, // push rbx
    0x48, 0x83, 0xEC, 0x20, // sub rsp, 0x20
    0x48, 0x89, 0xCB, // mov rbx, rcx
    0x48, 0x8B, 0x43, 0x28, // mov rax, [rbx+0x28]
    0x48, 0x85, 0xC0, // test rax, rax
    0x74, 0x06, // jz skip
    0x48, 0x8B, 0x4B, 0x30, // mov rcx, [rbx+0x30]
    0xFF, 0xD0, // call rax
    0x48, 0x8B, 0x4B, 0x10, // mov rcx, [rbx+0x10]
    0x48, 0x8B, 0x53, 0x18, // mov rdx, [rbx+0x18]
    0x4C, 0x8B, 0x43, 0x20, // mov r8, [rbx+0x20]
    0xFF, 0x53, 0x08, // call qword ptr [rbx+8]
    0x48, 0x89, 0x03, // mov [rbx], rax
    0x48, 0x83, 0xC4, 0x20, // add rsp, 0x20
    0x5B, // pop rbx
    0x31, 0xC0, // xor eax, eax
    0xC3, // ret
];

const MONO_CALL_STUB_OFF: usize = 0x38;

fn put_u64(buf: &mut [u8], off: usize, v: u64) {
    buf[off..off + 8].copy_from_slice(&v.to_le_bytes());
}

/// Вызов экспорта mono в процессе. func == 0 — экспорт недоступен, поток не создаётся.
fn remote_mono_call(
    p: &ProcessHandle,
    func: u64,
    mut args: [u64; 3],
    thread_attach: u64,
    domain: u64,
    cstrings: &[(usize, &str)],
) -> Result<u64, String> {
    if func == 0 {
        return Ok(0);
    }

    let mut buf = vec![0u8; MONO_CALL_STUB_OFF + MONO_CALL_STUB.len()];
    buf[MONO_CALL_STUB_OFF..].copy_from_slice(MONO_CALL_STUB);
    let mut str_at = Vec::with_capacity(cstrings.len());
    for &(idx, text) in cstrings {
        let off = buf.len();
        buf.extend_from_slice(text.as_bytes());
        buf.push(0);
        str_at.push((idx, off));
    }

    let remote = unsafe {
        VirtualAllocEx(
            p.handle,
            None,
            buf.len(),
            MEM_COMMIT | MEM_RESERVE,
            PAGE_EXECUTE_READWRITE,
        )
    };
    if remote.is_null() {
        return Err("VirtualAllocEx для вызова mono не удался".into());
    }

    struct RemotePage {
        process: HANDLE,
        ptr: *mut std::ffi::c_void,
        keep: bool,
    }
    impl Drop for RemotePage {
        fn drop(&mut self) {
            if self.keep || self.ptr.is_null() {
                return;
            }
            unsafe {
                let _ = VirtualFreeEx(self.process, self.ptr, 0, MEM_RELEASE);
            }
        }
    }
    let mut page = RemotePage {
        process: p.handle,
        ptr: remote,
        keep: false,
    };

    let base = remote as u64;
    for (idx, off) in str_at {
        if idx >= args.len() {
            return Err("внутренняя ошибка: индекс аргумента mono".into());
        }
        args[idx] = base + off as u64;
    }
    put_u64(&mut buf, 0, 0);
    put_u64(&mut buf, 8, func);
    put_u64(&mut buf, 16, args[0]);
    put_u64(&mut buf, 24, args[1]);
    put_u64(&mut buf, 32, args[2]);
    put_u64(&mut buf, 0x28, thread_attach);
    put_u64(&mut buf, 0x30, domain);
    p.write(base, &buf)?;

    let start = base + MONO_CALL_STUB_OFF as u64;
    let routine: LPTHREAD_START_ROUTINE = unsafe { std::mem::transmute(start as usize) };
    let thread = unsafe {
        CreateRemoteThread(
            p.handle,
            None,
            0,
            routine,
            Some(remote as *const std::ffi::c_void),
            0,
            None,
        )
    }
    .map_err(|e| format!("CreateRemoteThread: {e}"))?;

    let waited = unsafe { WaitForSingleObject(thread, 10_000) };
    if waited != WAIT_OBJECT_0 {
        // Поток ещё может исполнять stub — страницу не освобождаем.
        page.keep = true;
        let _ = unsafe { CloseHandle(thread) };
        return Err("таймаут вызова функции mono".into());
    }
    let result = read_u64(p, base)?;
    let _ = unsafe { CloseHandle(thread) };
    drop(page);
    Ok(result)
}

fn find_mono_class(
    p: &ProcessHandle,
    image: u64,
    ns: &str,
    class_name: &str,
    metadata_token: u32,
    mono_class_get: u64,
    mono_class_from_name: u64,
    mono_thread_attach: u64,
    domain: u64,
) -> Result<u64, String> {
    let ns = norm_namespace(ns);
    let label = class_label(&ns, class_name);
    let mut saw_null = false;
    let mut last_err: Option<String> = None;

    // Токен 0 или нулевой экспорт — mono_class_get недоступен, сразу fallback.
    if mono_class_get != 0 && metadata_token != 0 {
        match remote_mono_call(
            p,
            mono_class_get,
            [image, metadata_token as u64, 0],
            mono_thread_attach,
            domain,
            &[],
        ) {
            Ok(k) if k != 0 => return Ok(k),
            Ok(_) => saw_null = true,
            Err(e) => last_err = Some(e),
        }
    }

    if mono_class_from_name != 0 {
        match remote_mono_call(
            p,
            mono_class_from_name,
            [image, 0, 0],
            mono_thread_attach,
            domain,
            &[(1, ns.as_str()), (2, class_name)],
        ) {
            Ok(k) if k != 0 => return Ok(k),
            Ok(_) => {
                return Err(format!(
                    "MonoClass {label} не найден (mono_class_get и mono_class_from_name вернули 0)"
                ));
            }
            Err(e) => last_err = Some(e),
        }
    }

    if saw_null && last_err.is_none() {
        return Err(format!(
            "MonoClass {label} не найден (mono_class_get и mono_class_from_name вернули 0)"
        ));
    }
    if let Some(e) = last_err {
        return Err(e);
    }
    Err(format!(
        "MonoClass {label} не найден (mono_class_get и mono_class_from_name недоступны)"
    ))
}

fn find_field_in_class(
    p: &ProcessHandle,
    klass: u64,
    field_name: &str,
    off: &mut MonoOffsets,
) -> Result<(i32, u64), String> {
    // fields array + count
    let fields_offs = [0x98usize, 0x90, 0xA0, 0x88, 0xB0, 0x80];
    let count_offs = [0x100usize, 0xF8, 0x104, 0xF0, 0x110, 0xE0];
    let fname_offs = [0x8usize, 0x0, 0x10];
    let foff_offs = [0x18usize, 0x14, 0x1C, 0x20, 0x10];
    // sizeof MonoClassField ~ 0x20
    let stride_cands = [0x20usize, 0x28, 0x18, 0x30];

    for &fo in &fields_offs {
        let fields = match read_u64(p, klass + fo as u64) {
            Ok(v) if looks_ptr(v) => v,
            _ => continue,
        };
        for &co in &count_offs {
            let count = match read_i32(p, klass + co as u64) {
                Ok(c) if (0..=4096).contains(&c) => c as usize,
                _ => continue,
            };
            for &stride in &stride_cands {
                for i in 0..count {
                    let base = fields + (i * stride) as u64;
                    for &fno in &fname_offs {
                        let np = match read_u64(p, base + fno as u64) {
                            Ok(v) if looks_ptr(v) => v,
                            _ => continue,
                        };
                        let n = match read_cstring(p, np, 128) {
                            Ok(s) => s,
                            Err(_) => continue,
                        };
                        if n != field_name {
                            continue;
                        }
                        for &oo in &foff_offs {
                            let mut b = [0u8; 4];
                            if p.read(base + oo as u64, &mut b).is_err() {
                                continue;
                            }
                            let offset = i32::from_le_bytes(b);
                            // instance offsets usually ≥ object header; static can be small
                            if !(-1..=0x100000).contains(&offset) {
                                continue;
                            }
                            off.class_fields = fo;
                            off.class_field_count = co;
                            off.field_name = fno;
                            off.field_offset = oo;
                            return Ok((offset, base));
                        }
                    }
                }
            }
        }
    }
    Err(format!("Поле {field_name} не найдено в MonoClassField[]"))
}

fn resolve_vtable(p: &ProcessHandle, klass: u64, off: &mut MonoOffsets) -> Result<u64, String> {
    // klass->runtime_info->domain_vtables[0] или прямой vtable
    let ri_offs = [0xD0usize, 0xC8, 0xD8, 0xE0, 0xC0, 0xB8];
    for &rio in &ri_offs {
        let ri = match read_u64(p, klass + rio as u64) {
            Ok(v) if looks_ptr(v) => v,
            _ => continue,
        };
        for &vo in &[0x8usize, 0x0, 0x10] {
            let vt = match read_u64(p, ri + vo as u64) {
                Ok(v) if looks_ptr(v) => v,
                _ => continue,
            };
            // sanity: vtable->klass == klass
            if let Ok(vk) = read_u64(p, vt) {
                if vk == klass {
                    off.class_runtime_info = rio;
                    off.runtime_info_domain_vtables = vo;
                    return Ok(vt);
                }
            }
            // иногда domain_vtables — массив указателей
            if let Ok(vt2) = read_u64(p, vt) {
                if looks_ptr(vt2) {
                    if let Ok(vk) = read_u64(p, vt2) {
                        if vk == klass {
                            off.class_runtime_info = rio;
                            off.runtime_info_domain_vtables = vo;
                            return Ok(vt2);
                        }
                    }
                }
            }
        }
    }
    // fallback: некоторые билды хранят vtable прямо в klass
    for &vo in &[0xD8usize, 0xE0, 0xF0, 0xC8] {
        if let Ok(vt) = read_u64(p, klass + vo as u64) {
            if looks_ptr(vt) {
                if let Ok(vk) = read_u64(p, vt) {
                    if vk == klass {
                        return Ok(vt);
                    }
                }
            }
        }
    }
    Err("MonoVTable не найден для класса".into())
}

fn static_field_address(
    p: &ProcessHandle,
    vtable: u64,
    field_offset: i32,
    off: &mut MonoOffsets,
) -> Result<u64, String> {
    let data_offs = [0x48usize, 0x40, 0x50, 0x38, 0x30, 0x58, 0x60];
    for &d in &data_offs {
        let data = match read_u64(p, vtable + d as u64) {
            Ok(v) if looks_ptr(v) => v,
            _ => continue,
        };
        off.vtable_data = d;
        return Ok(data + field_offset as u64);
    }
    Err("vtable->data (static field storage) не найден".into())
}

const MAX_INSTANCES: usize = 64;

/// Все живые объекты с этим MonoVTable в private-куче. Адрес поля = объект + offset.
fn find_instance_field_addrs(
    p: &ProcessHandle,
    vtable: u64,
    field_offset: i32,
    limit: usize,
) -> Result<Vec<u64>, String> {
    let regions = p.regions(true)?;
    let needle = vtable.to_le_bytes();
    let mut addrs = Vec::new();
    for r in regions.iter().filter(|r| r.private && r.size <= 64 * 1024 * 1024) {
        let mut chunk = vec![0u8; r.size.min(4 * 1024 * 1024)];
        let mut offset = 0usize;
        while offset < r.size {
            let n = (r.size - offset).min(chunk.len());
            let slice = &mut chunk[..n];
            if p.read(r.base + offset as u64, slice).is_err() {
                offset += n;
                continue;
            }
            let mut i = 0usize;
            while i + 8 <= n {
                if slice[i..i + 8] == needle {
                    let obj = r.base + offset as u64 + i as u64;
                    let field_addr = obj.wrapping_add(field_offset as u64);
                    if !addrs.contains(&field_addr) {
                        addrs.push(field_addr);
                        if addrs.len() >= limit {
                            return Ok(addrs);
                        }
                    }
                }
                i += 8;
            }
            offset += n;
        }
    }
    if addrs.is_empty() {
        return Err(
            "Экземпляр класса не найден в куче (нет объекта с этим MonoVTable)".into(),
        );
    }
    Ok(addrs)
}

fn find_instance_address(
    p: &ProcessHandle,
    vtable: u64,
    field_offset: i32,
) -> Result<(u64, u64), String> {
    let addr = find_instance_field_addrs(p, vtable, field_offset, 1)?[0];
    let obj = addr.wrapping_sub(field_offset as u64);
    Ok((obj, addr))
}

fn attach_internal(pid: u32) -> Result<String, String> {
    {
        let mut g = state().lock();
        let stale = match g.as_ref() {
            Some(st) => st.pid != pid || !crate::process::process_alive(st.pid),
            None => false,
        };
        if stale {
            *g = None;
        }
    }
    let proc = ProcessHandle::open(pid)?;
    let (mono_base, mono_size, mono_name) = find_mono_module(pid)?;
    let export = resolve_export(&proc, mono_base, "mono_get_root_domain")
        .or_else(|_| resolve_export(&proc, mono_base, "mono_domain_get"))?;
    let mono_class_get = resolve_export(&proc, mono_base, "mono_class_get")?;
    let mono_class_from_name = resolve_export(&proc, mono_base, "mono_class_from_name")?;
    let mono_thread_attach = resolve_export(&proc, mono_base, "mono_thread_attach").unwrap_or(0);
    let domain = resolve_root_domain(&proc, export)?;
    let (image, offsets) = probe_assembly_csharp(&proc, domain)?;
    *state().lock() = Some(BridgeState {
        pid,
        mono_base,
        mono_size,
        domain,
        image,
        offsets,
        mono_class_get,
        mono_class_from_name,
        mono_thread_attach,
    });
    Ok(format!(
        "Mono bridge: {mono_name} @ 0x{mono_base:X}, domain=0x{domain:X}, Assembly-CSharp image=0x{image:X}"
    ))
}

fn with_bridge<T>(f: impl FnOnce(&ProcessHandle, &mut BridgeState) -> Result<T, String>) -> Result<T, String> {
    let mut g = state().lock();
    let st = g
        .as_mut()
        .ok_or_else(|| "Сначала Attach к процессу Unity (unity_mono_attach)".to_string())?;
    let proc = ProcessHandle::open(st.pid)?;
    f(&proc, st)
}

pub fn resolve_field_internal(spec: &FieldSpec) -> Result<ResolvedField, String> {
    with_bridge(|proc, st| {
        let mut off = st.offsets.clone();
        let klass = find_mono_class(
            proc,
            st.image,
            &spec.namespace,
            &spec.class_name,
            spec.metadata_token,
            st.mono_class_get,
            st.mono_class_from_name,
            st.mono_thread_attach,
            st.domain,
        )?;
        let (field_offset, _field_ptr) =
            find_field_in_class(proc, klass, &spec.field_name, &mut off)?;
        let vtable = resolve_vtable(proc, klass, &mut off)?;
        let (address, instance_base) = if spec.is_static {
            let addr = static_field_address(proc, vtable, field_offset, &mut off)?;
            (addr, None)
        } else {
            let (obj, addr) = find_instance_address(proc, vtable, field_offset)?;
            (addr, Some(obj))
        };
        st.offsets = off;
        Ok(ResolvedField {
            namespace: spec.namespace.clone(),
            class_name: spec.class_name.clone(),
            field_name: spec.field_name.clone(),
            field_type: spec.field_type.clone(),
            is_static: spec.is_static,
            field_offset,
            klass,
            vtable,
            address,
            instance_base,
        })
    })
}

/// MonoString: header (sync+vtable+…) — у Unity обычно length @ +0x10, chars @ +0x14 (UTF-16).
fn read_mono_string(p: &ProcessHandle, string_obj: u64) -> Result<String, String> {
    if string_obj == 0 {
        return Ok(String::new());
    }
    // length candidates
    for len_off in [0x10usize, 0x14, 0xC] {
        let len = read_i32(p, string_obj + len_off as u64)?;
        if !(0..=1024 * 1024).contains(&len) {
            continue;
        }
        let chars_off = len_off + 4;
        let mut raw = vec![0u8; (len as usize) * 2];
        if p.read(string_obj + chars_off as u64, &mut raw).is_err() {
            continue;
        }
        let u16s: Vec<u16> = raw
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&u16s));
    }
    Err("Не удалось прочитать MonoString".into())
}

fn write_mono_string(p: &ProcessHandle, string_obj: u64, value: &str) -> Result<(), String> {
    if string_obj == 0 {
        return Err("null MonoString".into());
    }
    for len_off in [0x10usize, 0x14, 0xC] {
        let old_len = read_i32(p, string_obj + len_off as u64)?;
        if !(0..=1024 * 1024).contains(&old_len) {
            continue;
        }
        let chars: Vec<u16> = value.encode_utf16().collect();
        if chars.len() > old_len as usize {
            return Err(format!(
                "Строка длиннее буфера MonoString ({} > {})",
                chars.len(),
                old_len
            ));
        }
        let chars_off = len_off + 4;
        let mut bytes = Vec::with_capacity(chars.len() * 2);
        for c in &chars {
            bytes.extend_from_slice(&c.to_le_bytes());
        }
        // добиваем нулём
        while bytes.len() < (old_len as usize) * 2 {
            bytes.push(0);
        }
        p.write(string_obj + len_off as u64, &(chars.len() as i32).to_le_bytes())?;
        p.write(string_obj + chars_off as u64, &bytes)?;
        return Ok(());
    }
    Err("Не удалось записать MonoString".into())
}

fn read_field_value_with(proc: &ProcessHandle, field: &ResolvedField) -> Result<FieldValueDto, String> {
    let ty = field.field_type.to_ascii_lowercase();
    let addr = field.address;
    let (value, msg) = match ty.as_str() {
        "int32" | "int" => {
            let v = read_i32(proc, addr)?;
            (serde_json::json!(v), format!("Int32 = {v}"))
        }
        "int64" | "long" => {
            let v = read_u64(proc, addr)? as i64;
            (serde_json::json!(v), format!("Int64 = {v}"))
        }
        "single" | "float" => {
            let v = read_f32(proc, addr)?;
            (serde_json::json!(v), format!("Single = {v}"))
        }
        "double" => {
            let v = read_f64(proc, addr)?;
            (serde_json::json!(v), format!("Double = {v}"))
        }
        "boolean" | "bool" => {
            let v = read_bool(proc, addr)?;
            (serde_json::json!(v), format!("Boolean = {v}"))
        }
        "string" => {
            let ptr = read_u64(proc, addr)?;
            let s = read_mono_string(proc, ptr)?;
            (serde_json::json!(s), format!("String = {s:?}"))
        }
        _ => return Err(format!("Тип {} не поддерживается", field.field_type)),
    };
    Ok(FieldValueDto {
        ok: true,
        address: addr,
        field_type: field.field_type.clone(),
        value,
        message: msg,
    })
}

pub fn read_field_value(field: &ResolvedField) -> Result<FieldValueDto, String> {
    with_bridge(|proc, _| read_field_value_with(proc, field))
}

enum FieldWrite {
    /// Ровно N байт: Boolean=1, Int32/Single=4, Int64/Double=8.
    Bytes(Vec<u8>),
    String(String),
}

fn json_i64(v: &serde_json::Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_u64().and_then(|u| i64::try_from(u).ok()))
        .or_else(|| v.as_f64().map(|f| f as i64))
        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}

fn json_f64(v: &serde_json::Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_i64().map(|i| i as f64))
        .or_else(|| v.as_str().and_then(|s| s.trim().replace(',', ".").parse().ok()))
}

fn json_bool(v: &serde_json::Value) -> Option<bool> {
    v.as_bool().or_else(|| {
        v.as_i64()
            .map(|i| i != 0)
            .or_else(|| {
                v.as_str().map(|s| {
                    let s = s.trim();
                    s == "1" || s.eq_ignore_ascii_case("true")
                })
            })
    })
}

/// Строго размер типа Mono, без лишних байт рядом с полем.
fn encode_field_write(field_type: &str, new_value: &serde_json::Value) -> Result<FieldWrite, String> {
    let ty = field_type.to_ascii_lowercase();
    let payload = match ty.as_str() {
        "boolean" | "bool" => {
            let v = json_bool(new_value).ok_or("Ожидался Boolean")?;
            FieldWrite::Bytes(vec![u8::from(v)])
        }
        "int32" | "int" => {
            let v = json_i64(new_value).ok_or("Ожидался Int32")? as i32;
            FieldWrite::Bytes(v.to_le_bytes().to_vec())
        }
        "int64" | "long" => {
            let v = json_i64(new_value).ok_or("Ожидался Int64")?;
            FieldWrite::Bytes(v.to_le_bytes().to_vec())
        }
        "single" | "float" => {
            let v = json_f64(new_value).ok_or("Ожидался Single")? as f32;
            FieldWrite::Bytes(v.to_le_bytes().to_vec())
        }
        "double" => {
            let v = json_f64(new_value).ok_or("Ожидался Double")?;
            FieldWrite::Bytes(v.to_le_bytes().to_vec())
        }
        "string" => {
            let s = new_value
                .as_str()
                .map(|s| s.to_string())
                .or_else(|| new_value.as_i64().map(|i| i.to_string()))
                .or_else(|| new_value.as_f64().map(|f| f.to_string()))
                .ok_or("Ожидалась строка")?;
            FieldWrite::String(s)
        }
        _ => return Err(format!("Тип {field_type} не поддерживается")),
    };
    if let FieldWrite::Bytes(ref b) = payload {
        let expect = match ty.as_str() {
            "boolean" | "bool" => 1,
            "int32" | "int" | "single" | "float" => 4,
            "int64" | "long" | "double" => 8,
            _ => b.len(),
        };
        if b.len() != expect {
            return Err(format!(
                "{field_type}: буфер должен быть {expect} байт, собрано {}",
                b.len()
            ));
        }
    }
    Ok(payload)
}

fn instance_targets(proc: &ProcessHandle, field: &ResolvedField) -> Result<Vec<u64>, String> {
    if field.is_static {
        return Ok(vec![field.address]);
    }
    let mut addrs = find_instance_field_addrs(proc, field.vtable, field.field_offset, MAX_INSTANCES)?;
    if !addrs.contains(&field.address) {
        addrs.insert(0, field.address);
    }
    Ok(addrs)
}

fn write_at(proc: &ProcessHandle, addr: u64, payload: &FieldWrite) -> Result<(), String> {
    match payload {
        FieldWrite::Bytes(bytes) => proc.write(addr, bytes),
        FieldWrite::String(s) => {
            let ptr = read_u64(proc, addr)?;
            write_mono_string(proc, ptr, s)
        }
    }
}

pub fn write_field_value(field: &ResolvedField, new_value: &serde_json::Value) -> Result<FieldValueDto, String> {
    with_bridge(|_, st| {
        let proc = ProcessHandle::open_vm_write(st.pid)?;
        let payload = encode_field_write(&field.field_type, new_value)?;
        let targets = instance_targets(&proc, field)?;
        let mut wrote = 0usize;
        let mut failures: Vec<String> = Vec::new();
        for addr in &targets {
            match write_at(&proc, *addr, &payload) {
                Ok(()) => wrote += 1,
                Err(e) => failures.push(format!("0x{addr:X}: {e}")),
            }
        }
        if wrote == 0 {
            return Err(if failures.is_empty() {
                "Запись не выполнена".into()
            } else {
                failures.join("; ")
            });
        }

        let read_addr = if targets.contains(&field.address) {
            field.address
        } else {
            targets[0]
        };
        let mut shown = field.clone();
        shown.address = read_addr;
        let mut dto = read_field_value_with(&proc, &shown)?;

        let mut listed = Vec::new();
        for addr in targets.iter().take(8) {
            let mut one = field.clone();
            one.address = *addr;
            match read_field_value_with(&proc, &one) {
                Ok(v) => listed.push(format!("0x{addr:X}={}", v.value)),
                Err(e) => listed.push(format!("0x{addr:X} ({e})")),
            }
        }
        let capped = if targets.len() >= MAX_INSTANCES {
            format!(", не больше {MAX_INSTANCES}")
        } else {
            String::new()
        };
        dto.message = format!(
            "перечитано: {} · записано {wrote}/{} экземпляр(ов){capped} · {}",
            dto.message,
            targets.len(),
            listed.join(", ")
        );
        if !failures.is_empty() {
            dto.message.push_str(&format!(" · ошибки: {}", failures.join("; ")));
        }
        dto.ok = true;
        Ok(dto)
    })
}

#[tauri::command]
pub fn unity_mono_attach(pid: u32) -> Result<String, String> {
    if pid == 0 {
        return Err("PID не задан".into());
    }
    attach_internal(pid)
}

#[tauri::command]
pub fn unity_mono_detach() -> Result<(), String> {
    *state().lock() = None;
    Ok(())
}

#[tauri::command]
pub fn unity_mono_resolve_field(spec: FieldSpec) -> Result<ResolvedField, String> {
    resolve_field_internal(&spec)
}

#[tauri::command]
pub fn unity_mono_read_field(field: ResolvedField) -> Result<FieldValueDto, String> {
    read_field_value(&field)
}

#[tauri::command]
pub fn unity_mono_write_field(
    field: ResolvedField,
    value: serde_json::Value,
) -> Result<FieldValueDto, String> {
    write_field_value(&field, &value)
}

#[tauri::command]
pub fn unity_mono_bridge_status() -> Result<HashMap<String, serde_json::Value>, String> {
    let g = state().lock();
    let mut m = HashMap::new();
    if let Some(st) = g.as_ref() {
        m.insert("attached".into(), serde_json::json!(true));
        m.insert("pid".into(), serde_json::json!(st.pid));
        m.insert("monoBase".into(), serde_json::json!(format!("0x{:X}", st.mono_base)));
        m.insert("domain".into(), serde_json::json!(format!("0x{:X}", st.domain)));
        m.insert("image".into(), serde_json::json!(format!("0x{:X}", st.image)));
        m.insert("monoSize".into(), serde_json::json!(st.mono_size));
    } else {
        m.insert("attached".into(), serde_json::json!(false));
    }
    Ok(m)
}
