//! Kick bağlantısını çözme, HLS listesi okuma ve ffmpeg/yt-dlp çağrıları.

use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::Value;
use url::Url;

use crate::detect::FRAME_BYTES;

const NO_WINDOW: u32 = 0x0800_0000;

pub fn tool(name: &str) -> PathBuf {
    let file = format!("{name}.exe");
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        let local = dir.join("bin").join(&file);
        if local.exists() {
            return local;
        }
    }
    PathBuf::from(file) // PATH üzerinden
}

fn command(name: &str) -> Command {
    let mut c = Command::new(tool(name));
    c.creation_flags(NO_WINDOW);
    c
}

#[derive(Clone, Debug)]
pub struct Segment {
    pub url: String,
    pub start: f64,
    pub dur: f64,
}

#[derive(Debug)]
pub struct Vod {
    pub id: String,
    pub title: String,
    pub duration: f64,
    /// tarama için (720p civarı)
    pub scan: Vec<Segment>,
    /// klip kesmek için (en yüksek kalite)
    pub best: Vec<Segment>,
}

pub fn check_link(link: &str) -> Result<(Url, String), String> {
    let url = Url::parse(link.trim()).map_err(|_| "Bu geçerli bir bağlantı değil.".to_string())?;
    let host = url.host_str().unwrap_or_default();
    if url.scheme() != "https" || !(host == "kick.com" || host == "www.kick.com") {
        return Err("Bir kick.com yayın tekrarı bağlantısı yapıştır.".into());
    }
    let parts: Vec<&str> = url.path_segments().map(|s| s.collect()).unwrap_or_default();
    let id = parts
        .iter()
        .position(|p| *p == "videos" || *p == "video")
        .and_then(|i| parts.get(i + 1))
        .map(|s| s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect::<String>())
        .filter(|s| !s.is_empty())
        .ok_or("Bu bir yayın tekrarı bağlantısı değil (…/videos/… olmalı).")?;
    Ok((url, id))
}

pub fn http() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36")
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(90))
        .build()
        .expect("http istemcisi")
}

pub async fn fetch(client: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    download(client, url, None).await
}

/// Parçanın yalnızca başı: ilk anahtar kare için 128 KB yeter (parça 3-4 MB).
pub async fn fetch_head(client: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    download(client, url, Some("bytes=0-131071")).await
}

async fn download(client: &reqwest::Client, url: &str, range: Option<&str>) -> Result<Vec<u8>, String> {
    let mut last = String::new();
    for attempt in 0..4 {
        let result = async {
            let mut request = client.get(url);
            if let Some(range) = range {
                request = request.header(reqwest::header::RANGE, range);
            }
            request.send().await?.error_for_status()?.bytes().await
        }
        .await;
        match result {
            Ok(b) => return Ok(b.to_vec()),
            Err(e) => last = e.without_url().to_string(),
        }
        tokio::time::sleep(Duration::from_millis(600 * (attempt + 1))).await;
    }
    Err(format!("Video parçası indirilemedi: {last}"))
}

async fn playlist(client: &reqwest::Client, url: &str) -> Result<Vec<Segment>, String> {
    let text = String::from_utf8_lossy(&fetch(client, url).await?).into_owned();
    let base = Url::parse(url).map_err(|e| e.to_string())?;
    let (mut out, mut at, mut dur) = (Vec::new(), 0.0, None::<f64>);
    for line in text.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            dur = rest.split(',').next().and_then(|d| d.parse().ok());
        } else if !line.is_empty() && !line.starts_with('#') {
            if let Some(d) = dur.take() {
                let u = base.join(line).map_err(|e| e.to_string())?;
                out.push(Segment { url: u.into(), start: at, dur: d });
                at += d;
            }
        }
    }
    if out.is_empty() {
        return Err("Video listesi boş geldi.".into());
    }
    Ok(out)
}

/// Yayın tekrarının m3u8 (video listesi) adreslerini yt-dlp'den alır.
fn resolve(url: &Url) -> Result<Value, String> {
    let out = command("yt-dlp")
        .args(["-J", "--no-warnings", "--no-playlist", "--no-update", "--"])
        .arg(url.as_str())
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("yt-dlp çalıştırılamadı: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let line = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("bilinmeyen hata");
        return Err(format!("Yayın açılamadı: {}", line.chars().take(220).collect::<String>()));
    }
    serde_json::from_slice(&out.stdout).map_err(|_| "yt-dlp çıktısı okunamadı.".to_string())
}

pub async fn open_vod(client: &reqwest::Client, link: &str) -> Result<Vod, String> {
    let (url, id) = check_link(link)?;
    let info = tokio::task::spawn_blocking(move || resolve(&url))
        .await
        .map_err(|e| e.to_string())??;

    let mut formats: Vec<(i64, String)> = info["formats"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| {
            let u = f["url"].as_str()?;
            let h = f["height"].as_i64()?;
            u.starts_with("https://").then(|| (h, u.to_string()))
        })
        .collect();
    if formats.is_empty() {
        if let Some(u) = info["url"].as_str().filter(|u| u.starts_with("https://")) {
            formats.push((720, u.to_string()));
        }
    }
    if formats.is_empty() {
        return Err("Bu yayında indirilebilir video bulunamadı.".into());
    }
    formats.sort_by_key(|f| f.0);
    let best_url = formats.last().unwrap().1.clone();
    let scan_url = formats.iter().min_by_key(|f| (f.0 - 720).abs()).unwrap().1.clone();

    let scan = playlist(client, &scan_url).await?;
    let best = if best_url == scan_url { scan.clone() } else { playlist(client, &best_url).await? };
    let duration = scan.last().map(|s| s.start + s.dur).unwrap_or(0.0);
    Ok(Vod {
        id,
        title: info["title"].as_str().unwrap_or("Kick yayını").to_string(),
        duration,
        scan,
        best,
    })
}

/// ffmpeg'e veriyi stdin'den verip stdout'taki ham 1280x720 kareleri tek tek işler.
/// `args` girişten sonraki süzgeç/kare sayısı ayarlarıdır.
fn decode(data: &[u8], args: &[&str], mut on_frame: impl FnMut(usize, &[u8])) -> Result<usize, String> {
    let mut c = command("ffmpeg");
    c.args(["-hide_banner", "-loglevel", "error", "-threads", "1", "-i", "pipe:0", "-an", "-sn"])
        .args(args)
        .args(["-pix_fmt", "rgb24", "-f", "rawvideo", "pipe:1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = c.spawn().map_err(|e| format!("ffmpeg çalıştırılamadı: {e}"))?;
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = child.stdout.take().unwrap();

    let mut count = 0;
    std::thread::scope(|scope| {
        scope.spawn(move || {
            // ilk kareyi alınca ffmpeg çıkar; yarım kalan yazma hata sayılmaz
            let _ = stdin.write_all(data);
        });
        let mut frame = vec![0u8; FRAME_BYTES];
        while stdout.read_exact(&mut frame).is_ok() {
            on_frame(count, &frame);
            count += 1;
        }
    });
    let _ = child.wait();
    Ok(count)
}

pub fn decode_frames(data: &[u8], fps: u32, on_frame: impl FnMut(usize, &[u8])) -> Result<usize, String> {
    let filter = format!("fps={fps},scale=1280:720:flags=bilinear");
    decode(data, &["-vf", &filter], on_frame)
}

/// Verinin ilk karesi (yarım parça da olabilir).
pub fn first_frame(data: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let mut first = None;
    decode(data, &["-frames:v", "1", "-vf", "scale=1280:720:flags=bilinear"], |_, f| first = Some(f.to_vec()))?;
    Ok(first)
}

/// Birleştirilmiş .ts dosyasından kesin sürelerle mp4 klip ve küçük resim üretir.
pub fn cut_clip(source: &Path, offset: f64, len: f64, thumb_at: f64, mp4: &Path, jpg: &Path) -> Result<(), String> {
    let run = |mut c: Command| -> Result<(), String> {
        let out = c
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| format!("ffmpeg çalıştırılamadı: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&out.stderr);
            Err(format!("Klip kesilemedi: {}", err.lines().last().unwrap_or("")))
        }
    };

    let encode = |video: &[&str]| {
        let mut c = command("ffmpeg");
        c.args(["-hide_banner", "-loglevel", "error", "-y", "-ss"])
            .arg(format!("{offset:.3}"))
            .arg("-i")
            .arg(source)
            .arg("-t")
            .arg(format!("{len:.3}"))
            .args(video)
            .args(["-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "160k", "-movflags", "+faststart"])
            .arg(mp4);
        run(c)
    };
    // Ekran kartı (NVIDIA) varsa onunla, yoksa işlemciyle.
    encode(&["-c:v", "h264_nvenc", "-preset", "p4", "-rc", "vbr", "-b:v", "8M", "-maxrate", "12M", "-bufsize", "16M"])
        .or_else(|_| encode(&["-c:v", "libx264", "-preset", "veryfast", "-crf", "20"]))?;

    let mut t = command("ffmpeg");
    t.args(["-hide_banner", "-loglevel", "error", "-y", "-ss"])
        .arg(format!("{thumb_at:.3}"))
        .arg("-i")
        .arg(mp4)
        .args(["-frames:v", "1", "-vf", "scale=480:-2", "-q:v", "4"])
        .arg(jpg);
    run(t)
}
