use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};

/// Returns unused working-set pages back to Windows standby memory.
pub fn trim_working_set() {
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}
