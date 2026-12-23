//! İlk açılışta eksik araçları (yt-dlp, ffmpeg) kendi resmî adreslerinden indirir.
//! Dosyalar programın yanındaki `bin` klasörüne konur.

use std::fs::File;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const YTDLP: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
const FFMPEG: &str = "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip";
const NO_WINDOW: u32 = 0x0800_0000;

fn bin() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(exe.parent().ok_or("Program klasörü bulunamadı.")?.join("bin"))
}

pub fn ready() -> bool {
    bin().is_ok_and(|bin| bin.join("yt-dlp.exe").is_file() && bin.join("ffmpeg.exe").is_file())
}

/// Eksik olanları indirir. `progress(ad, yüzde)` yüzde değiştikçe çağrılır.
pub async fn ensure(progress: impl Fn(&str, u8)) -> Result<(), String> {
    if ready() {
        return Ok(());
    }
    let bin = bin()?;
    std::fs::create_dir_all(&bin).map_err(|e| format!("Program klasörüne yazılamıyor: {e}"))?;
    // büyük dosya: toplam süre sınırı yok, yalnızca takılan bağlantı kesilir
    let client = reqwest::Client::builder()
        .user_agent("old-grandmaster")
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;

    let ytdlp = bin.join("yt-dlp.exe");
    if !ytdlp.is_file() {
        let part = bin.join("yt-dlp.part");
        download(&client, YTDLP, &part, |p| progress("yt-dlp", p)).await?;
        std::fs::rename(&part, &ytdlp).map_err(|e| format!("yt-dlp kaydedilemedi: {e}"))?;
    }

    let ffmpeg = bin.join("ffmpeg.exe");
    if !ffmpeg.is_file() {
        let zip = bin.join("ffmpeg.zip.part");
        download(&client, FFMPEG, &zip, |p| progress("ffmpeg", p)).await?;
        tauri::async_runtime::spawn_blocking(move || extract(&zip, &ffmpeg))
            .await
            .map_err(|e| e.to_string())??;
    }
    Ok(())
}

async fn download(client: &reqwest::Client, url: &str, to: &Path, progress: impl Fn(u8)) -> Result<(), String> {
    let failed = |e: reqwest::Error| format!("İndirilemedi, internet bağlantını kontrol et: {}", e.without_url());
    let mut response = client.get(url).send().await.map_err(failed)?.error_for_status().map_err(failed)?;
    let total = response.content_length().unwrap_or(0);
    let mut file = File::create(to).map_err(|e| format!("Program klasörüne yazılamıyor: {e}"))?;
    let (mut done, mut shown) = (0u64, 0u8);
    progress(0);
    while let Some(chunk) = response.chunk().await.map_err(failed)? {
        file.write_all(&chunk).map_err(|e| format!("Diske yazılamadı: {e}"))?;
        done += chunk.len() as u64;
        let percent = (done * 100).checked_div(total).unwrap_or(0).min(100) as u8;
        if percent != shown {
            shown = percent;
            progress(percent);
        }
    }
    Ok(())
}

/// Zip içindeki `.../bin/ffmpeg.exe` dosyasını Windows'un kendi tar aracıyla çıkarır.
fn extract(zip: &Path, target: &Path) -> Result<(), String> {
    let dir = zip.with_file_name("ffmpeg-gecici");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let system = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let status = Command::new(system.join(r"System32\tar.exe"))
        .arg("-xf")
        .arg(zip)
        .arg("-C")
        .arg(&dir)
        .args(["--strip-components", "2", "*/bin/ffmpeg.exe"])
        .creation_flags(NO_WINDOW)
        .status();
    let result = match status {
        Ok(s) if s.success() => std::fs::rename(dir.join("ffmpeg.exe"), target).map_err(|e| e.to_string()),
        Ok(_) => Err("arşiv açılamadı".into()),
        Err(e) => Err(e.to_string()),
    };
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(zip);
    result.map_err(|e| format!("ffmpeg hazırlanamadı: {e}"))
}
