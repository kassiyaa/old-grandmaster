# Old Grandmaster

Kick yayın tekrarından League of Legends ölüm anlarını bulup klip olarak çıkaran Windows programı.
Yayının tamamını diske indirmez; yalnızca bulduğu anları video olarak kaydeder.

> Resmî olmayan bir hayran projesidir. Riot Games, Kick ya da herhangi bir yayıncıyla bağlantısı yoktur.
> Kullanmadan önce [sorumluluk reddini](SORUMLULUK_REDDI.md) oku.

## Ekran görüntüleri

| Klip listesi | Tarama sürerken |
| --- | --- |
| ![Klip listesi](docs/klip-listesi.png) | ![Tarama](docs/tarama.png) |

| Yardım penceresi | İlk açılış |
| --- | --- |
| ![Yardım](docs/yardim.png) | ![İlk açılış](docs/ilk-acilis.png) |

<sub>Görüntülerdeki veriler örnektir; klip resimlerinin yerinde programın arması vardır.</sub>

## İndir ve kullan (taşınabilir sürüm)

Kurulum yoktur.

1. [Releases](../../releases) sayfasından `old-grandmaster-portable.zip` dosyasını indir ve bir klasöre çıkar.
2. `Old Grandmaster.exe` dosyasını aç.
3. İlk açılışta program gerekli iki aracı (yt-dlp ve FFmpeg) kendi resmî adreslerinden indirir. Bir kez olur; bitene kadar bekle.

Program imzalı olmadığı için Windows ilk açılışta "Windows bilgisayarınızı korudu" uyarısı gösterebilir.
"Ek bilgi" → "Yine de çalıştır" ile açılır. İçin rahat değilse kaynaktan kendin derle.

Ayarlar, saklanan ölüm anları ve küçük resimler programın yanındaki `veri` klasörüne yazılır.
`veri` klasörünü silersen program bunun yerine `%APPDATA%` klasörünü kullanır.

Gerekenler: Windows 10 ya da 11, internet bağlantısı, Microsoft Edge WebView2 (güncel Windows'ta yüklü gelir).

## Kullanım

1. **depolama klasörü** ile kliplerin kaydedileceği yeri seç.
2. Kick yayın tekrarı bağlantısını (`kick.com/.../videos/...`) yapıştır.
3. Ölümden önce ve sonra kaç saniye alınacağını ayarla.
4. Başlat düğmesine bas. Klipler bulundukça listeye düşer.

Video klasöründe yalnızca videolar bulunur. Tarama sonuna kadar yapıldıysa ölüm anları saklanır:
aynı bağlantıyı farklı sürelerle başlatırsan yayın yeniden taranmaz, yalnızca klipler kesilir.

## Nasıl çalışır

Yayın 10 saniyelik parçalardan oluşur. Program her parçanın yalnızca başındaki tek kareyi indirip
sağ üstteki skoru okur. Ölüm sayısı arttığında o aralığı tam indirip saniyede 4 kareyle tarar,
ölüm anını bulur ve klibi keser. Skor okunamazsa ölüm özeti paneline bakar.

## Sınırlar

- Algılama **belirli bir ekran düzenine** göre ayarlandı. Oyun arayüzü ölçeği farklıysa ya da yayındaki
  bir görsel skorun üstünü kapatıyorsa ölümler bulunamayabilir. Programdan elle ayarlanamaz.
- Maç biterken son saniyelerde olan bir ölüm kaçabilir.
- NVIDIA ekran kartı varsa klipler onunla, yoksa işlemciyle kesilir.
- Kick'te bir değişiklik olursa bağlantı açılamayabilir. `bin` klasöründeki `yt-dlp.exe` dosyasını silip programı
  yeniden aç; güncel sürümü indirir.

## Kaynaktan derleme

[Rust](https://rustup.rs) gerekir.

```powershell
.\build.ps1           # derler, programı Program\ klasörüne koyar
.\paketle.ps1         # dagitim\ içine kaynak klasörü ve taşınabilir zip üretir
```

## Lisans

Kod [MIT lisansıyla](LICENSE) açık kaynaktır: kullanabilir, değiştirebilir ve dağıtabilirsin.
Üçüncü taraf bileşenler kendi lisanslarına tabidir: [UCUNCU_TARAF_LISANSLARI.txt](UCUNCU_TARAF_LISANSLARI.txt).
Yazı fontu Pirata One, [SIL Open Font License](ui/pirata-OFL.txt) ile dağıtılır.
FFmpeg ve yt-dlp bu depoda ve pakette yer almaz. Program ilk açılışta bunları kendi adreslerinden indirir;
kendi lisanslarına tabidirler.

Old Grandmaster was created under Riot Games' "Legal Jibber Jabber" policy using assets owned by Riot Games.
Riot Games does not endorse or sponsor this project.
