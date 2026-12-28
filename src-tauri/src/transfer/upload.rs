use std::{collections::HashSet, fs::{self, File}, path::PathBuf};

use tokio::io::split;

use super::{
    broken::{blocking, Broken},
    place::free_name,
    queue::{Job, UploadItem},
    send::send,
    task::{ends_all, Progress, Task},
    tree::{below, local, note, on_disk, text},
};
use crate::{
    files::{error::FileError, list::stamp, names::RelPath},
    link::{
        frame::read_message,
        message::{Answer, Ask, IfExists, Stored, TransferStart},
    },
};

pub(super) async fn upload(task: &Task, item: UploadItem, into: RelPath) -> Result<(), Broken> {
    let source = item.source.clone();
    let metadata = blocking(move || Ok(fs::metadata(source)?)).await?;
    if metadata.is_dir() {
        return folder(task, item, into).await;
    }
    task.update(|info| (info.done, info.total) = (0, metadata.len()));
    let path = into.child(&item.name)?;
    one(task, item.source, path, item.exists, &mut Progress::new(task, 0)).await
}

async fn folder(task: &Task, item: UploadItem, into: RelPath) -> Result<(), Broken> {
    let source = item.source.clone();
    let tree = blocking(move || local(&source)).await?;
    let total = tree.items.iter().map(|item| item.size).sum();
    task.update(|info| (info.done, info.total) = (0, total));

    let name = task.guard(make_top(task, &item, &into)).await?;
    let top = into.child(&name)?;
    // Another try goes on in the folder that this one made.
    let made = UploadItem { source: item.source.clone(), name, exists: IfExists::Replace };
    task.inner.set_job(task.id, Job::Upload { item: made, into });
    let exists = if item.exists == IfExists::Replace { IfExists::Replace } else { IfExists::Refuse };

    let mut failures = tree.failures;
    let mut missing = HashSet::new();
    let mut progress = Progress::new(task, 0);
    for found in tree.items {
        let (parent, _) = found.path.parent_and_name()?;
        if missing.contains(&parent) {
            missing.insert(found.path);
            progress.next_file(found.size);
            continue;
        }
        let result = match below(&top, &found.path) {
            Err(error) => Err(error.into()),
            Ok(path) if found.folder => match task.guard(make(task, path)).await {
                Err(Broken::File(FileError::Exists)) if exists == IfExists::Replace => Ok(()),
                result => result,
            },
            Ok(path) => one(task, on_disk(&item.source, &found.path), path, exists, &mut progress).await,
        };
        if let Err(broken) = result {
            note(&mut failures, text(&found.path), match broken {
                Broken::File(error) => error,
                _ => FileError::Lost,
            });
            if ends_all(broken) {
                task.show_failures(failures);
                return Err(broken);
            }
            if found.folder {
                missing.insert(found.path);
            }
        }
        progress.next_file(found.size);
    }
    task.show_failures(failures);
    Ok(())
}

async fn make_top(task: &Task, item: &UploadItem, into: &RelPath) -> Result<String, Broken> {
    let mut taken = HashSet::new();
    loop {
        let name = free_name(&item.name, |name| taken.contains(name));
        match make(task, into.child(&name)?).await {
            Err(Broken::File(FileError::Exists)) if item.exists == IfExists::Replace => return Ok(name),
            Err(Broken::File(FileError::Exists)) if item.exists == IfExists::KeepBoth && taken.len() < 1000 => {
                taken.insert(name);
            }
            result => return result.map(|()| name),
        }
    }
}

async fn make(task: &Task, path: RelPath) -> Result<(), Broken> {
    match task.session.ask(Ask::CreateFolder { path }).await? {
        Answer::Done => Ok(()),
        Answer::Failed { error } => Err(error.into()),
        Answer::Page(_) => Err(FileError::Other.into()),
    }
}

async fn one(task: &Task, source: PathBuf, path: RelPath, exists: IfExists, progress: &mut Progress<'_>) -> Result<(), Broken> {
    let (file, stamp) = blocking(move || {
        let file = File::open(source)?;
        let stamp = stamp(&file.metadata()?)?;
        Ok((file, stamp))
    }).await?;
    task.guard(async {
        let (stream, _) = task.open(TransferStart::Upload { path, size: stamp.size, exists }).await?;
        let (mut reader, mut writer) = split(stream);
        let answer = read_message::<Stored>(&mut reader);
        let sending = send(&mut writer, file, 0, stamp, |done| progress.at(done));
        tokio::pin!(answer, sending);
        // The host can refuse in the middle of a file.
        let stored = tokio::select! {
            biased;
            sent = &mut sending => {
                sent?;
                answer.await?
            }
            early = &mut answer => match early? {
                Stored::Done { .. } => return sending.await,
                failed => failed,
            },
        };
        match stored {
            Stored::Done { .. } => Ok(()),
            Stored::Failed { error } => Err(error.into()),
        }
    }).await
}
