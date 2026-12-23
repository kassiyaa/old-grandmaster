#![windows_subsystem = "windows"]

mod detect;
mod media;
mod scan;
mod score;
mod setup;
mod tracker;

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

#[derive(Default)]
struct Job {
    cancel: Mutex<Option<Arc<AtomicBool>>>,
}

#[derive(Clone)]
struct Window(AppHandle);

impl scan::Sink for Window {
    fn send<T: serde::Serialize + Clone>(&self, name: &str, payload: T) {
        let _ = self.0.emit(name, payload);
    }
}

/// Taşınabilir sürüm: programın yanında "veri" klasörü varsa her şey oraya yazılır.
fn portable_dir() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.join("veri");
    dir.is_dir().then_some(dir)
}

/// Ayarların, ölüm anlarının ve küçük resimlerin durduğu klasör.
fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    match portable_dir() {
        Some(dir) => Ok(dir),
        None => app.path().app_config_dir().map_err(|e| e.to_string()),
    }
}

/// Kullanıcının seçtiği klip klasörünün yazıldığı ayar dosyası.
fn setting_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("klasor.txt"))
}

/// Seçilmiş ve hâlâ duran klip klasörü.
fn saved_folder(app: &AppHandle) -> Option<PathBuf> {
    let text = std::fs::read_to_string(setting_file(app).ok()?).ok()?;
    let dir = PathBuf::from(text.trim());
    dir.is_dir().then_some(dir)
}

/// Arayüzün klipleri oynatabilmesi için klasöre izin verir.
fn allow(app: &AppHandle, dir: &Path) -> Result<(), String> {
    app.asset_protocol_scope().allow_directory(dir, true).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_folder(app: AppHandle) -> Option<String> {
    let dir = saved_folder(&app)?;
    allow(&app, &dir).ok()?;
    Some(dir.to_string_lossy().into_owned())
}

/// Klasör seçme penceresini açar. Vazgeçilirse None döner.
#[tauri::command]
async fn pick_folder(app: AppHandle) -> Result<Option<String>, String> {
    let mut dialog = app.dialog().file();
    if let Some(current) = saved_folder(&app) {
        dialog = dialog.set_directory(current);
    }
    if let Some(window) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&window);
    }
    let Some(picked) = dialog.blocking_pick_folder() else {
        return Ok(None);
    };
    let dir = picked.into_path().map_err(|e| e.to_string())?;
    let file = setting_file(&app)?;
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(file, dir.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
    allow(&app, &dir)?;
    Ok(Some(dir.to_string_lossy().into_owned()))
}

/// Eksik araçları indirir; hepsi yerindeyse hemen döner.
#[tauri::command]
async fn prepare(app: AppHandle) -> Result<(), String> {
    setup::ensure(|name, percent| {
        let _ = app.emit("setup", (name, percent));
    })
    .await
}

#[tauri::command]
fn start(app: AppHandle, job: State<Job>, link: String, before: f64, after: f64) -> Result<(), String> {
    media::check_link(&link)?;
    if !setup::ready() {
        return Err("Gerekli araçlar henüz hazır değil.".into());
    }
    let data = data_dir(&app)?;
    let thumbs = data.join("kucuk");
    std::fs::create_dir_all(&thumbs).map_err(|e| e.to_string())?;
    allow(&app, &thumbs)?;
    let options = scan::Options {
        before: before.clamp(0.0, 60.0),
        after: after.clamp(1.0, 60.0),
        dir: saved_folder(&app).ok_or("Önce klip klasörünü seç.")?,
        range: (0.0, f64::INFINITY),
        thumbs,
        memory: Some(data.join("olumler")),
    };
    let mut slot = job.cancel.lock().unwrap();
    if slot.is_some() {
        return Err("Zaten bir tarama sürüyor.".into());
    }
    let cancel = Arc::new(AtomicBool::new(false));
    *slot = Some(cancel.clone());
    drop(slot);

    tauri::async_runtime::spawn(async move {
        let handle = Window(app.clone());
        let task = tauri::async_runtime::spawn(scan::run(handle, link, options, cancel.clone()));
        let result = match task.await {
            Ok(r) => r,
            Err(e) => Err(format!("Tarama beklenmedik şekilde durdu: {e}")),
        };
        // Arayüz "bitti"yi aldığında yeni tarama başlatılabilmeli.
        *app.state::<Job>().cancel.lock().unwrap() = None;
        match result {
            Ok(n) => {
                let _ = app.emit("finished", (n, cancel.load(Ordering::Relaxed)));
            }
            Err(e) => {
                let _ = app.emit("failed", e);
            }
        }
    });
    Ok(())
}

#[tauri::command]
fn stop(job: State<Job>) {
    if let Some(c) = job.cancel.lock().unwrap().as_ref() {
        c.store(true, Ordering::Relaxed);
    }
}

/// Klasörü (ya da içindeki bir klibi seçili halde) Gezgin'de açar.
#[tauri::command]
fn reveal(app: AppHandle, path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    if !path.exists() {
        return Err("Dosya bulunamadı.".into());
    }
    // Yalnızca kullanıcının seçtiği klasörlerin içi.
    if !app.asset_protocol_scope().is_allowed(&path) {
        return Err("Bu klasör açılamaz.".into());
    }
    let mut explorer = std::process::Command::new("explorer.exe");
    if path.is_dir() {
        explorer.arg(&path);
    } else {
        explorer.raw_arg(format!("/select,\"{}\"", path.to_string_lossy()));
    }
    explorer.spawn().map_err(|e| e.to_string())?;
    Ok(())
}

fn main() {
    if let Some(dir) = portable_dir() {
        std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", dir.join("webview"));
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Job::default())
        .invoke_handler(tauri::generate_handler![prepare, start, stop, reveal, get_folder, pick_folder])
        .run(tauri::generate_context!())
        .expect("uygulama başlatılamadı");
}
