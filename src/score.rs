//! Sağ üstteki K/D/A skorunu rakam kalıplarıyla okur.
//!
//! Oyunun yazı tipi sabit olduğu için genel amaçlı OCR yerine her rakam kendi
//! kalıbıyla karşılaştırılır. Emin olunamayan okuma atılır (None).

use crate::detect::W;

pub type Kda = (u32, u32, u32);

/// Skor yazısının bölgesi (1280x720). Soldaki altın rengi ikon min(r,g,b) ile elenir.
const X: usize = 1108;
const Y: usize = 3;
const RW: usize = 70;
const RH: usize = 16;

const SCALE: usize = 4;
const GW: usize = 10;
const GH: usize = 16;
const CHARS: &[u8] = b"0123456789/";
/// Kalıpların en/boy oranları (CHARS sırasıyla).
const RATIO: [f32; 11] = [0.734, 0.371, 0.689, 0.670, 0.676, 0.668, 0.754, 0.729, 0.731, 0.744, 0.569];
const MIN_SCORE: f32 = 0.75;
const MIN_MARGIN: f32 = 0.08;

const UW: usize = RW * SCALE;
const UH: usize = RH * SCALE;

#[derive(Clone, Copy)]
struct Part {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

fn unit(mut v: Vec<f32>) -> Vec<f32> {
    let mean = v.iter().sum::<f32>() / v.len() as f32;
    v.iter_mut().for_each(|p| *p -= mean);
    let norm = v.iter().map(|p| p * p).sum::<f32>().sqrt().max(1e-3);
    v.iter_mut().for_each(|p| *p /= norm);
    v
}

pub struct Reader {
    glyphs: Vec<Vec<f32>>,
}

impl Reader {
    pub fn new() -> Self {
        let sheet = image::load_from_memory(include_bytes!("../assets/digits.png"))
            .expect("rakam kalıpları okunamadı")
            .to_luma8();
        let glyphs = (0..CHARS.len())
            .map(|k| {
                let mut v = Vec::with_capacity(GW * GH);
                for y in 0..GH {
                    for x in 0..GW {
                        v.push(sheet.get_pixel((k * GW + x) as u32, y as u32).0[0] as f32);
                    }
                }
                unit(v)
            })
            .collect();
        Self { glyphs }
    }

    pub fn read(&self, rgb: &[u8]) -> Option<Kda> {
        let up = upscaled(rgb);
        let mut sorted = up.clone();
        sorted.sort_by(f32::total_cmp);
        let (low, high) = ((sorted[UW * UH / 2 - 1] + sorted[UW * UH / 2]) / 2.0, sorted[UW * UH - 1]);
        if high < 120.0 || high - low < 60.0 {
            return None;
        }
        let mut text = String::new();
        for part in parts(&up, low + (high - low) * 0.5) {
            for piece in split(&up, part, low) {
                text.push(self.classify(&up, piece)?);
            }
            if text.len() > 8 {
                return None;
            }
        }
        parse(&text)
    }

    fn classify(&self, up: &[f32], p: Part) -> Option<char> {
        let mut v = Vec::with_capacity(GW * GH);
        for j in 0..GH {
            let a = j * p.h / GH;
            let b = ((j + 1) * p.h / GH).max(a + 1);
            for i in 0..GW {
                let c = i * p.w / GW;
                let d = ((i + 1) * p.w / GW).max(c + 1);
                let mut sum = 0.0;
                for y in a..b {
                    for x in c..d {
                        sum += up[(p.y + y) * UW + p.x + x];
                    }
                }
                v.push(sum / ((b - a) * (d - c)) as f32);
            }
        }
        let v = unit(v);
        let ratio = p.w as f32 / p.h as f32;
        let (mut best, mut second, mut found) = (f32::MIN, f32::MIN, 0);
        for (k, glyph) in self.glyphs.iter().enumerate() {
            let dot: f32 = v.iter().zip(glyph).map(|(a, b)| a * b).sum();
            let score = dot - 0.35 * (ratio - RATIO[k]).abs();
            if score > best {
                second = best;
                best = score;
                found = k;
            } else if score > second {
                second = score;
            }
        }
        (best >= MIN_SCORE && best - second >= MIN_MARGIN).then_some(CHARS[found] as char)
    }
}

/// Bölgenin min(r,g,b) görüntüsü, 4 kat büyütülmüş (çift doğrusal).
fn upscaled(rgb: &[u8]) -> Vec<f32> {
    let mut src = [0f32; RW * RH];
    for y in 0..RH {
        for x in 0..RW {
            let i = ((Y + y) * W + X + x) * 3;
            src[y * RW + x] = rgb[i].min(rgb[i + 1]).min(rgb[i + 2]) as f32;
        }
    }
    let at = |i: usize, max: usize| {
        let s = ((i as f32 + 0.5) / SCALE as f32 - 0.5).clamp(0.0, (max - 1) as f32);
        let a = s as usize;
        (a, (a + 1).min(max - 1), s - a as f32)
    };
    let mut up = vec![0f32; UW * UH];
    for y in 0..UH {
        let (y0, y1, fy) = at(y, RH);
        for x in 0..UW {
            let (x0, x1, fx) = at(x, RW);
            let top = src[y0 * RW + x0] * (1.0 - fx) + src[y0 * RW + x1] * fx;
            let bottom = src[y1 * RW + x0] * (1.0 - fx) + src[y1 * RW + x1] * fx;
            up[y * UW + x] = top * (1.0 - fy) + bottom * fy;
        }
    }
    up
}

/// Eşiği geçen bağlı parçalar; kısa olanlar (gürültü) atılır, soldan sağa sıralanır.
fn parts(up: &[f32], threshold: f32) -> Vec<Part> {
    let mut seen = vec![false; UW * UH];
    let mut found = Vec::new();
    let mut stack = Vec::new();
    for start in 0..UW * UH {
        if seen[start] || up[start] <= threshold {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let (mut x0, mut y0, mut x1, mut y1) = (UW, UH, 0, 0);
        while let Some(at) = stack.pop() {
            let (x, y) = (at % UW, at / UW);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            for ny in y.saturating_sub(1)..(y + 2).min(UH) {
                for nx in x.saturating_sub(1)..(x + 2).min(UW) {
                    let n = ny * UW + nx;
                    if !seen[n] && up[n] > threshold {
                        seen[n] = true;
                        stack.push(n);
                    }
                }
            }
        }
        found.push(Part { x: x0, y: y0, w: x1 - x0, h: y1 - y0 });
    }
    let tallest = found.iter().map(|p| p.h).max().unwrap_or(0);
    found.retain(|p| p.h * 10 >= tallest * 7 && p.h >= 5 * SCALE);
    found.sort_by_key(|p| p.x);
    found
}

/// Birbirine değen rakamları (ör. "12") en boş sütundan böler.
fn split(up: &[f32], p: Part, low: f32) -> Vec<Part> {
    let ratio = p.w as f32 / p.h as f32;
    let count = (ratio / 0.72 + 0.5) as usize;
    if ratio < 0.9 || count < 2 {
        return vec![p];
    }
    let column = |i: usize| -> f32 { (0..p.h).map(|y| (up[(p.y + y) * UW + p.x + i] - low).max(0.0)).sum() };
    let mut cuts = vec![0];
    for k in 1..count {
        let middle = k * p.w / count;
        let reach = (p.w / (count * 3)).max(2);
        let from = (cuts[k - 1] + 1).max(middle.saturating_sub(reach));
        let to = (p.w - 1).min(middle + reach + 1);
        let Some(cut) = (from..to).min_by(|a, b| column(*a).total_cmp(&column(*b))) else {
            return vec![p];
        };
        cuts.push(cut);
    }
    cuts.push(p.w);
    cuts.windows(2).map(|c| Part { x: p.x + c[0], w: c[1] - c[0], ..p }).collect()
}

/// "1/3/0" -> (1, 3, 0)
fn parse(text: &str) -> Option<Kda> {
    let mut numbers = text.split('/').map(|n| if n.len() <= 2 { n.parse::<u32>().ok() } else { None });
    let kda = (numbers.next()??, numbers.next()??, numbers.next()??);
    numbers.next().is_none().then_some(kda)
}
