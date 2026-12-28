//! One command for each function of `src/api/api.ts`. The page never sends a full path.
use std::{collections::HashMap, path::PathBuf, sync::Arc};

use serde::Serialize;
use tauri::{async_runtime::block_on, AppHandle, Builder, Emitter, Manager, State, WebviewWindow, WindowEvent, Wry};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, FilePath};
use tauri_plugin_opener::{open_path, open_url};
use tokio::{sync::oneshot, task::spawn_blocking};

use super::{
    files::{Conflict, DownloadItem, UploadPlan},
    snapshot::{SessionView, TransferView},
    state::{App, Event},
    update::{self, Update, RELEASE_PAGE},
};
use crate::{
    files::list::Page,
    link::{identity::Identity, message::Access, person::{clean_name, AVATARS}},
    platform::folders::{computer_name, default_downloads, warning, Special},
    storage::settings::{Settings, Store},
};

type Core<'a> = State<'a, Arc<App>>;
type Result<T> = std::result::Result<T, String>;

#[derive(Serialize)]
struct Picked {
    folder: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    warning: Option<String>,
}

#[derive(Serialize)]
struct SettingsView {
    name: String,
    avatar: u8,
    downloads: String,
}

pub fn builder() -> Builder<Wry> {
    Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::Builder::new().open_js_links_on_click(false).build())
        .setup(|app| {
            let store = Store::open(&app.path().app_data_dir()?.join("settings.db"), defaults())?;
            let page = app.handle().clone();
            let core = block_on(App::start(Arc::new(store), Identity::new()?, true, move |event| show(&page, event)));
            app.manage(core);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.state::<Arc<App>>().busy() {
                    api.prevent_close();
                    let _ = window.emit("close-asked", ());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            session, transfers, quit, pick_folder, start_hosting, stop_hosting, answer, set_access, disconnect,
            start_looking, stop_looking, join, join_address, cancel_join, leave, list, create_folder, rename, remove,
            download, pick_upload, upload, cancel_transfer, resume_transfer, retry_transfer, clear_interrupted,
            open_downloads, settings, save_settings, pick_downloads, check_update, open_release_page, open_network_settings,
        ])
}

fn defaults() -> Settings {
    let name = clean_name(&computer_name());
    let avatar = (name.bytes().map(u32::from).sum::<u32>() % u32::from(AVATARS)) as u8;
    Settings { name, avatar, downloads: default_downloads() }
}

fn show(page: &AppHandle, event: Event) {
    let _ = match event {
        Event::Session(session) => page.emit("session", session),
        Event::Transfers(transfers) => page.emit("transfers", transfers),
        Event::Open(file) => {
            // Windows can take long to start a program.
            std::thread::spawn(move || open_path(file, None::<&str>));
            Ok(())
        }
    };
}

/// Shows a Windows dialog above the app and waits without blocking.
async fn pick<T: Send + 'static>(window: &WebviewWindow, show: impl FnOnce(FileDialogBuilder<Wry>, Box<dyn FnOnce(Option<T>) + Send>)) -> Option<T> {
    let (send, picked) = oneshot::channel();
    show(window.dialog().file().set_parent(window), Box::new(move |found| { let _ = send.send(found); }));
    picked.await.ok().flatten()
}

async fn pick_one_folder(window: &WebviewWindow) -> Option<PathBuf> {
    pick::<FilePath>(window, |dialog, done| dialog.pick_folder(done)).await?.into_path().ok()
}

fn opened(result: std::result::Result<(), tauri_plugin_opener::Error>) -> Result<()> {
    result.map_err(|_| "Windows could not open this.".into())
}

#[tauri::command]
fn session(core: Core<'_>) -> SessionView {
    core.session()
}

#[tauri::command]
fn transfers(core: Core<'_>) -> Vec<TransferView> {
    core.transfers()
}

#[tauri::command]
async fn quit(core: Core<'_>, app: AppHandle) -> Result<()> {
    core.quit().await;
    app.exit(0);
    Ok(())
}

#[tauri::command]
async fn pick_folder(core: Core<'_>, window: WebviewWindow) -> Result<Option<Picked>> {
    let Some(folder) = pick_one_folder(&window).await else { return Ok(None) };
    let picked = Picked { folder: folder.display().to_string(), warning: warning(&folder, &Special::of_this_pc()) };
    core.pick(folder);
    Ok(Some(picked))
}

#[tauri::command]
async fn start_hosting(core: Core<'_>) -> Result<()> {
    core.start_hosting().await
}

#[tauri::command]
async fn stop_hosting(core: Core<'_>) -> Result<()> {
    core.stop_hosting().await;
    Ok(())
}

#[tauri::command]
fn answer(core: Core<'_>, request: &str, access: Option<Access>) {
    core.answer(request, access);
}

#[tauri::command]
fn set_access(core: Core<'_>, guest: &str, access: Access) {
    core.set_access(guest, access);
}

#[tauri::command]
fn disconnect(core: Core<'_>, guest: &str) {
    core.disconnect(guest);
}

#[tauri::command]
async fn start_looking(core: Core<'_>) -> Result<()> {
    core.start_looking().await;
    Ok(())
}

#[tauri::command]
async fn stop_looking(core: Core<'_>) -> Result<()> {
    core.leave().await;
    Ok(())
}

#[tauri::command]
async fn join(core: Core<'_>, host: String) -> Result<()> {
    core.join(&host)
}

#[tauri::command]
async fn join_address(core: Core<'_>, address: String) -> Result<()> {
    core.join_address(&address)
}

#[tauri::command]
fn cancel_join(core: Core<'_>) {
    core.cancel_join();
}

#[tauri::command]
async fn leave(core: Core<'_>) -> Result<()> {
    core.leave().await;
    Ok(())
}

#[tauri::command]
async fn list(core: Core<'_>, path: Vec<String>, after: Option<String>) -> Result<Page> {
    core.list(path, after).await
}

#[tauri::command]
async fn create_folder(core: Core<'_>, path: Vec<String>) -> Result<()> {
    core.create_folder(path).await
}

#[tauri::command]
async fn rename(core: Core<'_>, from: Vec<String>, to: Vec<String>) -> Result<()> {
    core.rename(from, to).await
}

#[tauri::command]
async fn remove(core: Core<'_>, path: Vec<String>) -> Result<()> {
    core.remove(path).await
}

#[tauri::command]
async fn download(core: Core<'_>, items: Vec<DownloadItem>, open: Option<bool>) -> Result<()> {
    core.download(items, open == Some(true))
}

#[tauri::command]
async fn pick_upload(core: Core<'_>, window: WebviewWindow, kind: String, into: Vec<String>) -> Result<Option<UploadPlan>> {
    let sources = if kind == "folder" {
        pick_one_folder(&window).await.map(|folder| vec![folder])
    } else {
        let files = pick::<Vec<FilePath>>(&window, |dialog, done| dialog.pick_files(done)).await;
        files.map(|files| files.into_iter().filter_map(|file| file.into_path().ok()).collect())
    };
    match sources {
        Some(sources) => core.plan_upload(sources, into).await.map(Some),
        None => Ok(None),
    }
}

#[tauri::command]
async fn upload(core: Core<'_>, plan: u32, choices: HashMap<String, Conflict>) -> Result<()> {
    core.upload(plan, &choices)
}

#[tauri::command]
async fn cancel_transfer(core: Core<'_>, id: u32) -> Result<()> {
    core.cancel_transfer(id).await
}

#[tauri::command]
async fn resume_transfer(core: Core<'_>, id: u32) -> Result<()> {
    core.resume_transfer(id).await
}

#[tauri::command]
async fn retry_transfer(core: Core<'_>, id: u32) -> Result<()> {
    core.retry_transfer(id).await
}

#[tauri::command]
async fn clear_interrupted(core: Core<'_>) -> Result<()> {
    core.clear_interrupted().await
}

#[tauri::command]
async fn open_downloads(core: Core<'_>) -> Result<()> {
    let folder = core.store.settings().downloads;
    spawn_blocking(move || {
        std::fs::create_dir_all(&folder).map_err(|_| "The download folder is not there and cannot be made.")?;
        opened(open_path(folder, None::<&str>))
    }).await.map_err(|error| error.to_string())?
}

#[tauri::command]
fn settings(core: Core<'_>) -> SettingsView {
    let Settings { name, avatar, downloads } = core.store.settings();
    SettingsView { name, avatar, downloads: downloads.display().to_string() }
}

#[derive(serde::Deserialize)]
struct Me {
    name: String,
    avatar: u8,
}

#[tauri::command]
fn save_settings(core: Core<'_>, settings: Me) -> Result<()> {
    core.store.save_person(&settings.name, settings.avatar).map_err(|error| error.to_string())
}

#[tauri::command]
async fn pick_downloads(core: Core<'_>, window: WebviewWindow) -> Result<Option<String>> {
    let Some(folder) = pick_one_folder(&window).await else { return Ok(None) };
    core.store.save_downloads(&folder).map_err(|error| error.to_string())?;
    Ok(Some(folder.display().to_string()))
}

#[tauri::command]
async fn check_update(app: AppHandle) -> Result<Update> {
    update::check(app.package_info().version.to_string()).await
}

#[tauri::command]
async fn open_release_page() -> Result<()> {
    opened(open_url(RELEASE_PAGE, None::<&str>))
}

#[tauri::command]
async fn open_network_settings() -> Result<()> {
    opened(open_url("ms-settings:network", None::<&str>))
}
