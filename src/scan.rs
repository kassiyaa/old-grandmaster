//! Yayını baştan sona tarar; bulunan her ölüm için hemen klip üretir.
//!
//! Hız için her 10 saniyelik parçanın yalnızca başı (ilk anahtar kare) indirilir.
//! Ölüm sayısı artınca o aralık tam indirilip saniyede 4 kareyle taranır.
//! Bulunan ölüm anları saklanır: aynı yayın yeniden istenirse (ör. süreler değişince)
//! tarama yapılmadan yalnızca klipler kesilir.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use futures::stream::{self, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::detect::{Detector, Signals};
use crate::media::{self, Segment, Vod};
use crate::tracker::{Death, Tracker};

/// Taramanın olaylarını dinleyen taraf (program penceresi ya da ölçüm aracı).
pub trait Sink: Clone + Send + 'static {
    fn send<T: Serialize + Clone>(&self, name: &str, payload: T);
}

#[derive(Clone, Serialize)]
pub struct Info {
    pub title: String,
    pub duration: f64,
    pub dir: String,
}

#[derive(Clone, Serialize)]
pub struct Progress {
    pub done: f64,
    pub total: f64,
    pub deaths: u32,
}

#[derive(Clone, Serialize)]
pub struct Clip {
    pub index: u32,
    pub at: f64,
    pub video: String,
    pub thumb: String,
    pub kda: Option<String>,
}

pub struct Options {
    pub before: f64,
    pub after: f64,
    /// yalnızca videoların yazıldığı klasör
    pub dir: PathBuf,
    /// küçük resimler ve geçici dosyalar (video klasörüne karışmasın)
    pub thumbs: PathBuf,
    /// yayının taranacak kısmı (saniye)
    pub range: (f64, f64),
    /// bulunan ölüm anlarının saklandığı klasör
    pub memory: Option<PathBuf>,
}

/// Algılama yöntemi değişirse artır: eski kayıtlar kullanılmaz, yayın yeniden taranır.
const MEMORY_VERSION: u32 = 1;

#[derive(Clone, Serialize, Deserialize)]
struct Found {
    index: u32,
    at: f64,
    kda: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Memory {
    version: u32,
    deaths: Vec<Found>,
}

fn recall(file: &Path) -> Option<Vec<Found>> {
    let memory: Memory = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    (memory.version == MEMORY_VERSION && !memory.deaths.is_empty()).then_some(memory.deaths)
}

fn remember(file: &Path, mut deaths: Vec<Found>) -> std::io::Result<()> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    deaths.sort_by_key(|d| d.index);
    std::fs::write(file, serde_json::to_vec(&Memory { version: MEMORY_VERSION, deaths })?)
}

/// [from, to] aralığını kapsayan parçaları indirip birleştirir.
async fn download_range(
    client: &reqwest::Client,
    segments: &[Segment],
    from: f64,
    to: f64,
) -> Result<(f64, Vec<u8>), String> {
    let wanted: Vec<&Segment> = segments.iter().filter(|s| s.start + s.dur > from && s.start < to).collect();
    let start = wanted.first().ok_or("Aralık video dışında.")?.start;
    let mut data = Vec::new();
    let urls: Vec<String> = wanted.iter().map(|s| s.url.clone()).collect();
    let mut parts = stream::iter(urls)
        .map(|url| {
            let client = client.clone();
            async move { media::fetch(&client, &url).await }
        })
        .buffered(4);
    while let Some(part) = parts.next().await {
        data.extend_from_slice(&part?);
    }
    Ok((start, data))
}

/// Ölümün kesin anı: aralığı saniyede 4 kareyle tarar. Yeni ölüm sayısı (ya da panel)
/// en az bir saniye görünmüyorsa None döner: seyrek örnek yanlış okunmuştur.
async fn locate(client: &reqwest::Client, vod: &Vod, detector: Arc<Detector>, death: Death) -> Option<f64> {
    let (from, to) = (death.after, death.time + 2.5);
    let Ok((start, data)) = download_range(client, &vod.scan, from, to).await else {
        return Some(death.time);
    };
    let found = tokio::task::spawn_blocking(move || {
        let (mut first, mut hits) = (None, 0);
        media::decode_frames(&data, 4, |i, frame| {
            let t = start + i as f64 / 4.0;
            if t < from || t > to {
                return;
            }
            let signals = detector.analyze(frame);
            let hit = match death.number {
                Some(number) => signals.kda.is_some_and(|k| k.1 == number),
                None => signals.recap,
            };
            if hit {
                first.get_or_insert(t);
                hits += 1;
            }
        })
        .ok()?;
        first.filter(|_| hits >= 4)
    })
    .await;
    found.ok().flatten()
}

/// Parçanın ilk karesini inceler. Baş kısım yetmezse parçanın tamamı indirilir.
async fn sample(client: &reqwest::Client, url: &str, detector: Arc<Detector>) -> Result<Option<Signals>, String> {
    let look = |data: Vec<u8>, detector: Arc<Detector>| async move {
        tokio::task::spawn_blocking(move || media::first_frame(&data).map(|f| f.map(|f| detector.analyze(&f))))
            .await
            .unwrap_or_else(|e| Err(e.to_string()))
    };
    let head = media::fetch_head(client, url).await?;
    if let Some(signals) = look(head, detector.clone()).await? {
        return Ok(Some(signals));
    }
    look(media::fetch(client, url).await?, detector).await
}

async fn make_clip(
    client: reqwest::Client,
    vod: Arc<Vod>,
    detector: Arc<Detector>,
    options: Arc<Options>,
    index: u32,
    death: Death,
    log: Arc<Mutex<Vec<Found>>>,
) -> Result<Option<Clip>, String> {
    let Some(at) = locate(&client, &vod, detector, death).await else {
        return Ok(None);
    };
    let kda = death.kda.map(|(k, d, a)| format!("{k}/{d}/{a}"));
    let found = Found { index, at, kda };
    log.lock().unwrap().push(found.clone());
    cut(client, vod, options, found).await.map(Some)
}

/// Ölüm anının çevresini en yüksek kalitede indirip klip yapar.
async fn cut(client: reqwest::Client, vod: Arc<Vod>, options: Arc<Options>, found: Found) -> Result<Clip, String> {
    let Found { index, at, kda } = found;
    let from = (at - options.before).max(0.0);
    let to = (at + options.after).min(vod.duration);
    let (start, data) = download_range(&client, &vod.best, from, to).await?;

    let secs = at as u64;
    let stem = format!("olum_{index:03}_{:02}-{:02}-{:02}", secs / 3600, secs / 60 % 60, secs % 60);
    let source = options.thumbs.join(format!("{stem}.tmp.ts"));
    let mp4 = options.dir.join(format!("{stem}.mp4"));
    let jpg = options.thumbs.join(format!("{stem}.jpg"));

    tokio::task::spawn_blocking(move || {
        std::fs::write(&source, &data).map_err(|e| format!("Diske yazılamadı: {e}"))?;
        drop(data);
        let thumb_at = (at - from - 0.3).max(0.0);
        let result = media::cut_clip(&source, from - start, to - from, thumb_at, &mp4, &jpg);
        let _ = std::fs::remove_file(&source);
        result?;
        Ok(Clip {
            index,
            at,
            video: mp4.to_string_lossy().into_owned(),
            thumb: jpg.to_string_lossy().into_owned(),
            kda,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Yayın daha önce tarandıysa: saklanan ölüm anlarından klipleri yeni sürelerle keser.
async fn recut<S: Sink>(
    app: S,
    client: reqwest::Client,
    vod: Arc<Vod>,
    options: Arc<Options>,
    deaths: Vec<Found>,
    cancel: Arc<AtomicBool>,
) -> Result<u32, String> {
    let total = deaths.len() as u32;
    let duration = vod.duration;
    app.send("status", "Klipler yeniden kesiliyor…");
    let mut results = stream::iter(deaths)
        .map(|found| {
            let (client, vod, options, cancel) = (client.clone(), vod.clone(), options.clone(), cancel.clone());
            async move {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                Some(cut(client, vod, options, found).await)
            }
        })
        .buffer_unordered(3);

    let mut done = 0;
    while let Some(result) = results.next().await {
        match result {
            Some(Ok(clip)) => app.send("clip", clip),
            Some(Err(e)) => app.send("warning", e),
            // durduruldu: başlamış kesimler bitsin diye döngüden çıkılmaz
            None => continue,
        }
        done += 1;
        let done = duration * f64::from(done) / f64::from(total);
        app.send("progress", Progress { done, total: duration, deaths: total });
    }
    Ok(total)
}

pub async fn run<S: Sink>(app: S, link: String, options: Options, cancel: Arc<AtomicBool>) -> Result<u32, String> {
    let client = media::http();
    app.send("status", "Yayın açılıyor…");
    let vod = Arc::new(media::open_vod(&client, &link).await?);
    let mut options = options;
    let short: String = vod.id.chars().take(8).collect();
    options.dir = options.dir.join(&short);
    options.thumbs = options.thumbs.join(&short);
    for dir in [&options.dir, &options.thumbs] {
        std::fs::create_dir_all(dir).map_err(|e| format!("Klasör açılamadı: {e}"))?;
    }
    let options = Arc::new(options);
    app.send(
        "info",
        Info {
            title: vod.title.clone(),
            duration: vod.duration,
            dir: options.dir.to_string_lossy().into_owned(),
        },
    );
    let memory = options.memory.as_ref().map(|dir| dir.join(format!("{}.json", vod.id)));
    if let Some(deaths) = memory.as_deref().and_then(recall) {
        return recut(app, client, vod, options, deaths, cancel).await;
    }
    app.send("status", "Ölümler aranıyor…");
    let log: Arc<Mutex<Vec<Found>>> = Arc::default();

    let detector = Arc::new(Detector::new());
    // İndirme ağırlıklı iş: çekirdek sayısından bağımsız 16 istek.
    let workers = 16;
    let cutting = Arc::new(Semaphore::new(3));
    let mut clips: JoinSet<()> = JoinSet::new();

    let range = options.range;
    let wanted: Vec<Segment> = vod.scan.iter().filter(|s| s.start + s.dur > range.0 && s.start < range.1).cloned().collect();
    let mut results = stream::iter(wanted)
        .map(|segment| {
            let client = client.clone();
            let detector = detector.clone();
            let cancel = cancel.clone();
            async move {
                if cancel.load(Ordering::Relaxed) {
                    return (segment, Ok(None));
                }
                let sample = sample(&client, &segment.url, detector).await;
                (segment, sample)
            }
        })
        .buffered(workers);

    let mut tracker = Tracker::default();
    let mut deaths = 0;
    let mut failed = 0;
    let mut scanned_any = false;

    while let Some((segment, sample)) = results.next().await {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        match sample {
            Ok(signals) => {
                failed = 0;
                scanned_any |= signals.is_some();
                if let Some(death) = signals.and_then(|s| tracker.push(segment.start, s)) {
                    deaths += 1;
                    let job = make_clip(client.clone(), vod.clone(), detector.clone(), options.clone(), deaths, death, log.clone());
                    let (app, cutting, cancel) = (app.clone(), cutting.clone(), cancel.clone());
                    clips.spawn(async move {
                        let Ok(_permit) = cutting.acquire_owned().await else { return };
                        if cancel.load(Ordering::Relaxed) {
                            return;
                        }
                        match job.await {
                            Ok(Some(clip)) => app.send("clip", clip),
                            Ok(None) => {}
                            Err(e) => app.send("warning", e),
                        }
                    });
                }
            }
            Err(e) => {
                failed += 1;
                app.send("warning", e);
                if failed >= 25 {
                    return Err("Video parçaları art arda okunamadı, tarama durduruldu.".into());
                }
            }
        }
        app.send(
            "progress",
            Progress { done: segment.start + segment.dur, total: vod.duration, deaths },
        );
    }
    drop(results);

    if !cancel.load(Ordering::Relaxed) {
        if !scanned_any {
            return Err("Videodan hiç kare okunamadı.".into());
        }
        app.send("status", "Son klipler hazırlanıyor…");
    }
    while clips.join_next().await.is_some() {}
    // Yalnızca sonuna kadar yapılmış tarama saklanır.
    if let Some(file) = memory.filter(|_| !cancel.load(Ordering::Relaxed)) {
        let found = std::mem::take(&mut *log.lock().unwrap());
        if let Err(e) = remember(&file, found) {
            app.send("warning", format!("Ölüm anları kaydedilemedi: {e}"));
        }
    }
    Ok(deaths)
}
