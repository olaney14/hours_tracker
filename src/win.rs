use windows::{
    Win32::{Foundation::*, System::{
        ProcessStatus::*, Threading::*
    }}, core::{Error, PWSTR, Result}
};

pub fn extract_process_info(pid: u32) -> Result<Process> {
    let mut process_name = "<unknown>".to_string();
    let mut process_path = "<unknown>".to_string();

    unsafe {
        let process = OpenProcess(
            PROCESS_QUERY_INFORMATION | PROCESS_VM_READ,
            None,
            pid
        );

        if let Ok(process) = process {
            let mut handle = HMODULE::default();
            let mut cb_needed = 0u32;

            if EnumProcessModules(
                process,
                &mut handle,
                std::mem::size_of::<HMODULE>() as u32,
                &mut cb_needed
            ).is_ok() {
                let mut name_buf = [0u16; MAX_PATH as usize];
                let mut path_buf = vec![0u16; 1024];
                let mut path_size = path_buf.len() as u32;

                QueryFullProcessImageNameW(
                    process,
                    PROCESS_NAME_WIN32,
                    PWSTR(path_buf.as_mut_ptr()),
                    &mut path_size
                )?;

                let len = GetModuleBaseNameW(
                    process,
                    handle,
                    &mut name_buf
                );

                if path_size > 0 {
                    process_path = String::from_utf16_lossy(&path_buf[..path_size as usize]);
                }

                if len > 0 {
                    process_name = String::from_utf16_lossy(&name_buf[..len as usize]).to_string();
                    
                }
            }

            CloseHandle(process)?;
        }
    }

    Ok(Process {
        path: process_path,
        name: process_name,
        pid
    })
}

pub fn strip_exe_suffix(name: &str) -> String {
    if name.ends_with(".exe") {
        return name[0..name.len() - 4].to_string();
    }

    name.to_string()
}

pub fn get_process_by_name(name: &str) -> Option<Process> {
    if let Ok(processes) = get_running_processes() {
        for process in processes {
            if strip_exe_suffix(name) == strip_exe_suffix(&process.name) {
                return Some(process);
            }
        }
    }

    None
}

pub fn get_process_by_name_fuzzy(name: &str) -> Option<Process> {
    if let Ok(processes) = get_running_processes() {
        for process in processes {
            if strip_exe_suffix(&name.to_lowercase()) == strip_exe_suffix(&process.name.to_lowercase()) {
                return Some(process);
            }
        }
    }

    None
}

pub struct Process {
    pub pid: u32,
    pub name: String,
    pub path: String,
}

pub fn get_running_processes() -> Result<Vec<Process>> {
    let mut processes = [0u32; 1024];
    let mut cb_needed = 0u32;

    unsafe {
        if EnumProcesses(
            processes.as_mut_ptr(),
            (processes.len() * std::mem::size_of::<u32>()) as u32,
            &mut cb_needed
        ).is_err() {
            return Err(Error::from_win32());
        }
    }

    let process_count = cb_needed as usize / std::mem::size_of::<u32>();
    let mut out_processes = Vec::with_capacity(process_count);

    for &pid in &processes[..process_count] {
        if pid != 0 {
            if let Ok(proc) = extract_process_info(pid) {
                out_processes.push(proc);
            }
        }
    }

    Ok(out_processes)
}