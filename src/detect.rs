//! Tek bir kareden LoL ölüm işaretlerini okur.
//!
//!   1. Sağ üstteki skorda ölüm sayısı (asıl ölçü)
//!   2. Sol üstteki ölüm özeti paneli (market ve skor tablosu açıkken de görünür)
//!
//! İkisi de yalnızca LoL ekranında bulunur; başka oyun ya da video klip üretmez.
//! Analiz kareleri her zaman 1280x720'dir.

use crate::score::{Kda, Reader};

pub const W: usize = 1280;
pub const H: usize = 720;
pub const FRAME_BYTES: usize = W * H * 3;

/// Ölüm özetinin iki üst düğmesi: ölüyken 0.95+, diğer ekranlarda en çok 0.49 ölçüldü.
const RECAP_MIN: f32 = 0.75;
/// Düğmelerin sol üst köşeleri (1280x720, arayüz ölçeğiyle birlikte büyür).
const RECAP_AT: [(f32, f32); 2] = [(5.0, 4.0), (137.0, 4.0)];
/// Yayıncının arayüz ölçeği farklı olabilir: kalıplar birkaç boyutta hazırlanır.
const SCALES: [f32; 5] = [1.0, 0.92, 1.08, 0.85, 1.16];

struct Template {
    w: usize,
    h: usize,
    /// ortalaması çıkarılmış pikseller
    zero: Vec<f32>,
    norm: f32,
}

impl Template {
    fn from_gray(w: usize, h: usize, px: &[f32]) -> Self {
        let mean = px.iter().sum::<f32>() / px.len() as f32;
        let zero: Vec<f32> = px.iter().map(|v| v - mean).collect();
        let norm = zero.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-3);
        Self { w, h, zero, norm }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Signals {
    /// sağ üstteki K/D/A, okunabildiyse
    pub kda: Option<Kda>,
    pub recap: bool,
}

pub struct Detector {
    /// her ölçek için (sol düğme, sağ düğme)
    recap: Vec<[Template; 2]>,
    score: Reader,
}

fn scaled(png: &[u8]) -> Vec<Template> {
    let img = image::load_from_memory(png).expect("şablon okunamadı").to_luma8();
    SCALES
        .iter()
        .map(|s| {
            let w = (img.width() as f32 * s).round() as u32;
            let h = (img.height() as f32 * s).round() as u32;
            let r = image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle);
            let px: Vec<f32> = r.pixels().map(|p| p.0[0] as f32).collect();
            Template::from_gray(w as usize, h as usize, &px)
        })
        .collect()
}

impl Detector {
    pub fn new() -> Self {
        let left = scaled(include_bytes!("../assets/recap_sol.png"));
        let right = scaled(include_bytes!("../assets/recap_sag.png"));
        Self {
            recap: left.into_iter().zip(right).map(|(l, r)| [l, r]).collect(),
            score: Reader::new(),
        }
    }

    pub fn analyze(&self, rgb: &[u8]) -> Signals {
        debug_assert_eq!(rgb.len(), FRAME_BYTES);
        Signals { kda: self.score.read(rgb), recap: self.recap(rgb) }
    }

    /// Ölüm özeti paneli açık mı? İki üst düğme de yerinde olmalı.
    fn recap(&self, rgb: &[u8]) -> bool {
        const RW: usize = 200;
        const RH: usize = 36;
        let mut roi = [0f32; RW * RH];
        for y in 0..RH {
            for x in 0..RW {
                let i = (y * W + x) * 3;
                roi[y * RW + x] = 0.299 * rgb[i] as f32 + 0.587 * rgb[i + 1] as f32 + 0.114 * rgb[i + 2] as f32;
            }
        }
        self.recap.iter().zip(SCALES).any(|(pair, scale)| {
            pair.iter().zip(RECAP_AT).all(|(t, (x, y))| {
                let (ex, ey) = ((x * scale).round() as usize, (y * scale).round() as usize);
                let ys = ey.saturating_sub(3)..=(ey + 3).min(RH - t.h);
                ys.flat_map(|y| (ex.saturating_sub(3)..=(ex + 3).min(RW - t.w)).map(move |x| (x, y)))
                    .any(|(x, y)| ncc(&roi, RW, t, x, y) >= RECAP_MIN)
            })
        })
    }
}

fn ncc(roi: &[f32], stride: usize, t: &Template, x: usize, y: usize) -> f32 {
    let (mut sum, mut sq, mut dot) = (0f32, 0f32, 0f32);
    for row in 0..t.h {
        let line = &roi[(y + row) * stride + x..][..t.w];
        let tline = &t.zero[row * t.w..][..t.w];
        for (v, tv) in line.iter().zip(tline) {
            sum += v;
            sq += v * v;
            dot += v * tv;
        }
    }
    let n = (t.w * t.h) as f32;
    let var = sq - sum * sum / n;
    // Düz (dokusuz) alanlar eşleşme sayılmaz.
    if var < n * 80.0 {
        return 0.0;
    }
    dot / (var.sqrt() * t.norm)
}
