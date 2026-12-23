//! Aralıklı örneklerden (parça başına bir kare, ~10 sn) "yeni ölüm var" kararını verir.
//!
//! Asıl ölçü skordaki ölüm sayısıdır: sayı ekranda kaldığı için seyrek bakmak yeter,
//! artış hangi iki örnek arasında olduysa o aralık sonradan sık karelerle taranır.
//! Skor bir süredir okunamıyorsa ölüm özeti panelinin açılmasına bakılır.

use crate::detect::Signals;
use crate::score::Kda;

/// Skor bu kadar saniye içinde okunmuşsa kararı o verir.
const LIVE: f64 = 25.0;
/// Daha uzun okunamayan bir aradan sonra sayı yeniden başlangıç kabul edilir.
const GAP: f64 = 60.0;
/// İki klip arasında en az bu kadar süre olur.
const APART: f64 = 8.0;

#[derive(Clone, Copy)]
pub struct Death {
    /// ölümün olmadığı bilinen son örnek (saniye)
    pub after: f64,
    /// ölümün ilk görüldüğü örnek
    pub time: f64,
    /// skordaki yeni ölüm sayısı; panelden bulunduysa None
    pub number: Option<u32>,
    pub kda: Option<Kda>,
}

#[derive(Default)]
pub struct Tracker {
    /// kesinleşmiş ölüm sayısı ve en son görüldüğü an
    count: Option<(u32, f64)>,
    /// bir kez görülen farklı sayı (ilk okuma, yeni maç ya da yanlış okuma)
    other: Option<u32>,
    recap: bool,
    /// skor okunamazken panelden bildirilip skora henüz yansımamış ölüm sayısı
    unscored: u32,
    previous: f64,
    last: Option<f64>,
}

impl Tracker {
    pub fn push(&mut self, time: f64, signals: Signals) -> Option<Death> {
        let before = std::mem::replace(&mut self.previous, time);
        let opened = signals.recap && !std::mem::replace(&mut self.recap, signals.recap);

        if let Some(kda) = signals.kda {
            let deaths = kda.1;
            match self.count {
                Some((count, _)) if deaths == count => {
                    self.count = Some((count, time));
                    self.other = None;
                    self.unscored = 0;
                }
                // 1 ya da 2 artış ölümdür; sık tarama yeni sayıyı bulamazsa klip atılır.
                Some((count, seen)) if deaths > count && deaths - count <= 2 && time - seen <= GAP => {
                    self.count = Some((deaths, time));
                    self.other = None;
                    let unscored = std::mem::take(&mut self.unscored);
                    if deaths - count <= unscored {
                        return None;
                    }
                    return self.report(Death { after: seen, time, number: Some(deaths), kda: Some(kda) });
                }
                _ if self.other == Some(deaths) => {
                    self.count = Some((deaths, time));
                    self.other = None;
                    self.unscored = 0;
                }
                _ => self.other = Some(deaths),
            }
        }

        let live = self.count.is_some_and(|(_, seen)| time - seen <= LIVE);
        if opened && !live {
            if self.count.is_some() {
                self.unscored += 1;
            }
            return self.report(Death { after: before, time, number: None, kda: None });
        }
        None
    }

    fn report(&mut self, death: Death) -> Option<Death> {
        if self.last.is_some_and(|last| (death.time - last).abs() < APART) {
            return None;
        }
        self.last = Some(death.time);
        Some(death)
    }
}
