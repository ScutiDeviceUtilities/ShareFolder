use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
};

use super::{
    broken::{blocking, Broken},
    place::{free_space, move_free, reveal, PartFile},
    queue::{discard, Job},
    receive::{receive, Partial},
    task::{ends_all, Progress, Task},
    tree::{below, note, on_disk, remote, text},
};
use crate::{
    files::{change::move_new, error::FileError, names::RelPath},
    link::message::{Stamp, TransferStart},
    storage::settings::Interrupted,
};

pub(super) async fn file(task: &Task, path: RelPath, saved: Option<Interrupted>) -> Result<PathBuf, Broken> {
    let mut saved = saved;
    let mut begun = false;
    let result = fetch(task, &path, &mut saved, &mut begun).await;
    let Some(left) = saved else { return result };
    let keep = match result {
        Err(Broken::Link) => true,
        // The host may share another folder this time.
        Err(Broken::File(_)) => !begun,
        _ => false,
    };
    if !keep {
        task.inner.set_job(task.id, Job::File { path, saved: None });
        let store = task.inner.store.clone();
        let _ = blocking(move || {
            discard(&store, &left.part);
            Ok(())
        }).await;
    }
    result
}

async fn fetch(task: &Task, path: &RelPath, saved: &mut Option<Interrupted>, begun: &mut bool) -> Result<PathBuf, Broken> {
    let mut partial = None;
    if let Some(old) = saved.clone() {
        let opened = blocking(move || Ok(OpenOptions::new().read(true).write(true).open(old.part)?)).await;
        if let Ok(file) = opened {
            partial = Some(task.guard(async { Ok(Partial::read(file).await?) }).await?);
        }
    }
    let expect = saved.as_ref().filter(|_| partial.is_some()).map(|saved| saved.stamp);
    let from = match (&partial, expect) {
        (Some(partial), Some(stamp)) if partial.done <= stamp.size => partial.done,
        _ => 0,
    };
    let start = TransferStart::Download { path: path.clone(), from, expect };
    let (mut stream, stamp) = task.guard(task.open(start)).await?;
    *begun = true;

    let partial = match partial {
        Some(mut partial) => {
            if expect != Some(stamp) || partial.done != from {
                partial.restart().await?;
            }
            partial
        }
        None => {
            if let Some(old) = saved.take() {
                let _ = task.inner.store.forget_interrupted(&old.part);
            }
            let (file, record) = create(task, path, stamp).await?;
            *saved = Some(record);
            Partial::new(file)
        }
    };
    let Some(record) = saved.as_mut() else { return Err(FileError::Other.into()) };
    record.stamp = stamp;
    let _ = task.inner.store.keep_interrupted(record);
    task.inner.set_job(task.id, Job::File { path: path.clone(), saved: Some(record.clone()) });

    let (done, size) = (partial.done, stamp.size);
    let folder = record.part.parent().map(Path::to_path_buf).ok_or(FileError::Other)?;
    enough_space(folder.clone(), size - done).await?;
    task.update(|info| (info.done, info.total) = (done, size));
    let mut progress = Progress::new(task, done);
    task.guard(receive(&mut stream, partial, size, || Ok(()), |done| progress.at(done))).await?;

    let (part, name) = (record.part.clone(), path.parts().last().cloned().ok_or(FileError::BadName)?);
    Ok(blocking(move || {
        reveal(&part);
        let name = move_free(&part, &folder, &name)?;
        Ok(folder.join(name))
    }).await?)
}

async fn create(task: &Task, path: &RelPath, stamp: Stamp) -> Result<(File, Interrupted), FileError> {
    let folder = task.downloads();
    let path = path.clone();
    blocking(move || {
        let (_, name) = path.parent_and_name()?;
        fs::create_dir_all(&folder)?;
        let (mut part, file) = PartFile::create(&folder, name)?;
        part.keep();
        let record = Interrupted { part: part.path.clone(), target: folder.join(name), stamp, path: path.clone() };
        Ok((file, record))
    }).await
}

async fn enough_space(folder: PathBuf, needed: u64) -> Result<(), FileError> {
    blocking(move || if free_space(&folder)? < needed { Err(FileError::DiskFull) } else { Ok(()) }).await
}

pub(super) async fn folder(task: &Task, path: RelPath) -> Result<(), Broken> {
    let mut total = 0;
    let mut meter = super::meter::Meter::new(0);
    task.update(|info| (info.done, info.total) = (0, 0));
    let tree = task.guard(remote(&task.session, &path, |size| {
        total += size;
        if meter.due(0).is_some() {
            task.update(|info| info.total = total);
        }
    })).await?;
    task.update(|info| info.total = total);

    let downloads = task.downloads();
    let name = path.parts().last().cloned().ok_or(FileError::BadName)?;
    let top = blocking(move || {
        fs::create_dir_all(&downloads)?;
        if free_space(&downloads)? < total {
            return Err(FileError::DiskFull);
        }
        new_folder(&downloads, &name)
    }).await?;

    let mut failures = tree.failures;
    let mut missing = HashSet::new();
    let mut progress = Progress::new(task, 0);
    for item in tree.items {
        let (parent, _) = item.path.parent_and_name()?;
        if missing.contains(&parent) {
            missing.insert(item.path);
            progress.next_file(item.size);
            continue;
        }
        let target = on_disk(&top, &item.path);
        let result = if item.folder {
            blocking(move || Ok(fs::create_dir(target)?)).await.map_err(Broken::from)
        } else {
            one(task, below(&path, &item.path)?, target, &mut progress).await
        };
        if let Err(broken) = result {
            note(&mut failures, text(&item.path), match broken {
                Broken::File(error) => error,
                _ => FileError::Lost,
            });
            if ends_all(broken) {
                task.show_failures(failures);
                return Err(broken);
            }
            if item.folder {
                missing.insert(item.path);
            }
        }
        progress.next_file(item.size);
    }
    task.show_failures(failures);
    Ok(())
}

async fn one(task: &Task, path: RelPath, target: PathBuf, progress: &mut Progress<'_>) -> Result<(), Broken> {
    let start = TransferStart::Download { path, from: 0, expect: None };
    let (mut stream, stamp) = task.guard(task.open(start)).await?;
    let goal = target.clone();
    let (part, file) = blocking(move || {
        let folder = goal.parent().ok_or(FileError::Other)?;
        let name = goal.file_name().and_then(|name| name.to_str()).ok_or(FileError::BadName)?;
        if free_space(folder)? < stamp.size {
            return Err(FileError::DiskFull);
        }
        PartFile::create(folder, name)
    }).await?;
    task.guard(receive(&mut stream, Partial::new(file), stamp.size, || Ok(()), |done| progress.at(done))).await?;
    Ok(blocking(move || {
        reveal(&part.path);
        move_new(&part.path, &target)
    }).await?)
}

fn new_folder(parent: &Path, name: &str) -> Result<PathBuf, FileError> {
    for _ in 0..20 {
        let free = super::place::free_name(name, |name| fs::symlink_metadata(parent.join(name)).is_ok());
        let folder = parent.join(free);
        match fs::create_dir(&folder) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            result => return result.map(|()| folder).map_err(FileError::from),
        }
    }
    Err(FileError::Exists)
}
