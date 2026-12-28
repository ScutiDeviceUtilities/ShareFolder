use std::{
    os::windows::ffi::OsStrExt,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Arc,
    },
    thread,
};

use windows::{
    core::{implement, Ref, Result, HRESULT, HSTRING, PCWSTR},
    Win32::{
        Foundation::E_ABORT,
        Storage::FileSystem::GetDriveTypeW,
        System::{
            Com::{CoCreateInstance, CLSCTX_ALL, COINIT_APARTMENTTHREADED},
            WindowsProgramming::DRIVE_FIXED,
        },
        UI::Shell::{
            FileOperation, IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem, SHCreateItemFromParsingName,
            FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, TSF_DELETE_RECYCLE_IF_POSSIBLE,
        },
    },
};

use super::error::FileError;
use crate::platform::com::Com;

const LONGEST: usize = 260;

/// Moves an item to the Recycle Bin, or keeps it. It never deletes for good. Blocks.
pub fn recycle(path: &Path) -> std::result::Result<(), FileError> {
    let path = shell_path(path)?;
    let work = thread::spawn(move || {
        let _com = Com::enter(COINIT_APARTMENTTHREADED);
        move_to_bin(&path).unwrap_or(false)
    });
    if work.join().unwrap_or(false) { Ok(()) } else { Err(FileError::NotRecyclable) }
}

/// The shell does not know the `\\?\` form.
fn shell_path(path: &Path) -> std::result::Result<HSTRING, FileError> {
    let text = path.to_str().ok_or(FileError::NotRecyclable)?;
    let text = text.strip_prefix(r"\\?\").unwrap_or(text);
    let mut start = text.chars();
    let on_drive = start.next().is_some_and(|letter| letter.is_ascii_alphabetic()) && start.next() == Some(':') && start.next() == Some('\\');
    if !on_drive || start.next().is_none() || path.as_os_str().encode_wide().count() >= LONGEST {
        return Err(FileError::NotRecyclable);
    }
    let drive = HSTRING::from(&text[..3]);
    if unsafe { GetDriveTypeW(&drive) } != DRIVE_FIXED {
        return Err(FileError::NotRecyclable);
    }
    Ok(HSTRING::from(text))
}

fn move_to_bin(path: &HSTRING) -> Result<bool> {
    let seen = Arc::new(Seen::default());
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(path, None)?;
        let work: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        work.SetOperationFlags(FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE | FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT)?;
        let sink: IFileOperationProgressSink = Watch(seen.clone()).into();
        work.DeleteItem(&item, &sink)?;
        work.PerformOperations()?;
        if work.GetAnyOperationsAborted()?.as_bool() {
            return Ok(false);
        }
    }
    Ok(seen.in_bin.load(SeqCst) && !seen.lost.load(SeqCst))
}

#[derive(Default)]
struct Seen {
    in_bin: AtomicBool,
    lost: AtomicBool,
}

#[implement(IFileOperationProgressSink)]
struct Watch(Arc<Seen>);

impl IFileOperationProgressSink_Impl for Watch_Impl {
    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> Result<()> {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 { Err(E_ABORT.into()) } else { Ok(()) }
    }

    fn PostDeleteItem(&self, _: u32, _: Ref<IShellItem>, result: HRESULT, in_bin: Ref<IShellItem>) -> Result<()> {
        let kept = result.is_ok() && in_bin.is_some();
        if kept { &self.0.in_bin } else { &self.0.lost }.store(true, SeqCst);
        Ok(())
    }

    fn StartOperations(&self) -> Result<()> { Ok(()) }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> { Ok(()) }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> { Ok(()) }
    fn ResetTimer(&self) -> Result<()> { Ok(()) }
    fn PauseTimer(&self) -> Result<()> { Ok(()) }
    fn ResumeTimer(&self) -> Result<()> { Ok(()) }
}
