use std::{collections::{HashMap, HashSet}, path::PathBuf};

use serde::{Deserialize, Serialize};
use tokio::task::spawn_blocking;

use super::state::{App, Mode};
use crate::{
    files::{list::{Kind, Page}, names::RelPath},
    guest::client::GuestSession,
    link::message::{Answer, Ask, IfExists},
    transfer::queue::{Queue, UploadItem},
};

type Result<T> = std::result::Result<T, String>;

const NOT_JOINED: &str = "You are not connected to a host.";

/// Files that the user picked, until the page says what to do with names that exist.
pub(super) struct Plan {
    id: u32,
    into: RelPath,
    items: Vec<(PathBuf, String)>,
}

#[derive(Debug, Serialize)]
pub struct UploadPlan {
    pub id: u32,
    pub names: Vec<String>,
    pub conflicts: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
pub enum Conflict {
    Replace,
    KeepBoth,
    Skip,
}

#[derive(Debug, Deserialize)]
pub struct DownloadItem {
    pub path: Vec<String>,
    pub kind: Kind,
}

fn parse(path: Vec<String>) -> Result<RelPath> {
    RelPath::parse(path).map_err(|error| error.to_string())
}

impl App {
    pub async fn list(&self, path: Vec<String>, after: Option<String>) -> Result<Page> {
        page(&self.joined()?, parse(path)?, after).await
    }

    pub async fn create_folder(&self, path: Vec<String>) -> Result<()> {
        self.order(Ask::CreateFolder { path: parse(path)? }).await
    }

    pub async fn rename(&self, from: Vec<String>, to: Vec<String>) -> Result<()> {
        self.order(Ask::Rename { from: parse(from)?, to: parse(to)? }).await
    }

    pub async fn remove(&self, path: Vec<String>) -> Result<()> {
        self.order(Ask::Delete { path: parse(path)? }).await
    }

    pub fn download(&self, items: Vec<DownloadItem>, open: bool) -> Result<()> {
        self.joined()?;
        let queue = self.queue().ok_or(NOT_JOINED)?;
        let items = items.into_iter().map(|item| Ok((parse(item.path)?, item.kind))).collect::<Result<_>>()?;
        let ids = queue.download(items);
        if open {
            self.state().open.extend(ids);
            // It may be complete already.
            self.queue_changed(&queue.list());
        }
        Ok(())
    }

    pub async fn plan_upload(&self, sources: Vec<PathBuf>, into: Vec<String>) -> Result<UploadPlan> {
        let into = parse(into)?;
        let session = self.joined()?;
        let mut items = Vec::new();
        for source in sources {
            let name = source.file_name().ok_or("Choose a folder, not a whole drive.")?.to_string_lossy().into_owned();
            items.push((source, name));
        }
        let mut there = HashSet::new();
        let mut after = None;
        loop {
            let page = page(&session, into.clone(), after).await?;
            there.extend(page.entries.into_iter().map(|entry| entry.name.to_lowercase()));
            after = page.next;
            if after.is_none() {
                break;
            }
        }
        let names: Vec<String> = items.iter().map(|(_, name)| name.clone()).collect();
        let conflicts = names.iter().filter(|name| there.contains(&name.to_lowercase())).cloned().collect();
        let mut state = self.state();
        let id = state.next_plan;
        state.next_plan += 1;
        state.plan = Some(Plan { id, into, items });
        Ok(UploadPlan { id, names, conflicts })
    }

    pub fn upload(&self, plan: u32, choices: &HashMap<String, Conflict>) -> Result<()> {
        self.joined()?;
        let plan = self.state().plan.take_if(|own| own.id == plan).ok_or("Choose the files again.")?;
        let items = plan.items.into_iter().filter_map(|(source, name)| {
            let exists = match choices.get(&name) {
                Some(Conflict::Skip) => return None,
                Some(Conflict::Replace) => IfExists::Replace,
                Some(Conflict::KeepBoth) => IfExists::KeepBoth,
                None => IfExists::Refuse,
            };
            Some(UploadItem { source, name, exists })
        });
        self.queue().ok_or(NOT_JOINED)?.upload(items.collect(), plan.into);
        Ok(())
    }

    pub async fn cancel_transfer(&self, id: u32) -> Result<()> {
        self.on_queue(move |queue| queue.cancel(id)).await
    }

    pub async fn resume_transfer(&self, id: u32) -> Result<()> {
        self.joined().map_err(|_| "Join the host again, then continue.")?;
        self.on_queue(move |queue| queue.resume(id)).await
    }

    pub async fn retry_transfer(&self, id: u32) -> Result<()> {
        self.joined().map_err(|_| "Join the host again, then try again.")?;
        self.on_queue(move |queue| queue.retry(id)).await
    }

    pub async fn clear_interrupted(&self) -> Result<()> {
        self.on_queue(Queue::clear_interrupted).await
    }

    fn joined(&self) -> Result<GuestSession> {
        match &self.state().mode {
            Mode::Joined(joined) => Ok(joined.session.clone()),
            _ => Err(NOT_JOINED.into()),
        }
    }

    async fn order(&self, what: Ask) -> Result<()> {
        match self.joined()?.ask(what).await.map_err(|error| error.to_string())? {
            Answer::Done => Ok(()),
            answer => Err(refused(&answer)),
        }
    }

    async fn on_queue(&self, work: impl FnOnce(&Queue) + Send + 'static) -> Result<()> {
        let Some(queue) = self.queue() else { return Ok(()) };
        spawn_blocking(move || work(&queue)).await.map_err(|error| error.to_string())
    }
}

async fn page(session: &GuestSession, path: RelPath, after: Option<String>) -> Result<Page> {
    match session.ask(Ask::List { path, after }).await.map_err(|error| error.to_string())? {
        Answer::Page(page) => Ok(page),
        answer => Err(refused(&answer)),
    }
}

fn refused(answer: &Answer) -> String {
    match answer {
        Answer::Failed { error } => error.to_string(),
        _ => "The host sent a wrong answer.".into(),
    }
}
