# Chrome Web Mağazası'na yükleme

Paket: `node extension/build.mjs` → `extension/build/idc-chrome-web-store.zip`. Görseller: `gorseller/`.

## Mağaza sürümünün farkı

- **YouTube'da indirme yok.** Google, YouTube videosu indirmeyi kolaylaştıran eklentileri reddediyor
  ([kural](https://developer.chrome.com/docs/webstore/troubleshooting#prohibited-products)). O siteye özgü
  kod pakete girmez, site de engellenir. IDC klasöründen yüklenen eklentide ve programın kendisinde
  YouTube çalışmaya devam eder.
- `tabs` izni istenmez, site izni yalnız `http` ve `https` adresleridir, `key` alanı yoktur.
- Kimliğini mağaza verir; IDC'nin eklentiyi kabul etmesi için bu kimliğin IDC'ye eklenmesi gerekir.

## Sıra

1. <https://chrome.google.com/webstore/devconsole> adresinde geliştirici hesabı aç (bir kerelik kayıt ücreti var).
2. **Yeni öğe ekle** → `idc-chrome-web-store.zip` dosyasını yükle. Henüz incelemeye gönderme.
3. Sayfadaki 32 harflik **öğe kimliğini** al ve IDC'ye ekle (`extension/ids.json`,
   `src-tauri/src/integration.rs`, `packaging/linux/postinst.sh`), yeni IDC sürümü yayımla.
   Bu yapılmadan mağazadan kurulan eklenti "uygulama bulunamadı" der.
4. Aşağıdaki alanları doldur ve incelemeye gönder.

Aynı tarayıcıda iki eklenti birden açık olmamalı: mağazadakini kurunca klasörden yükleneni kaldır, yoksa
her indirme iki kez yakalanır.

---

## Mağaza girişi (Store listing)

**Kategori:** Araçlar (Tools) · **Diller:** Türkçe, İngilizce
**Ana sayfa:** `https://github.com/fyildirim-debug/internetdownloadcenter`
**Destek:** `https://github.com/fyildirim-debug/internetdownloadcenter/issues`
**Yetişkin içeriği:** hayır
**Mağaza simgesi:** `gorseller/simge-128.png` · **Küçük tanıtım:** `gorseller/kucuk-tanitim-440x280.png` ·
**Geniş tanıtım:** `gorseller/genis-tanitim-1400x560.png`
**Ekran görüntüleri:** Türkçe için `gorseller/tr`, İngilizce için `gorseller/en` (sırasıyla 1–4)

### Ayrıntılı açıklama — Türkçe

```
Tarayıcıda başlayan indirmeleri bilgisayarınızdaki Internet Download Center (IDC) uygulamasına aktarır. IDC dosyayı aynı anda birden çok bağlantıyla indirir, yarım kalan indirmeyi kaldığı yerden sürdürür.

Bu eklenti tek başına çalışmaz. Önce ücretsiz ve açık kaynaklı IDC uygulamasını kurun (Windows ve Linux):
https://github.com/fyildirim-debug/internetdownloadcenter/releases/latest

NELER YAPAR
• Tıkladığınız indirmeyi yakalar ve IDC'ye aktarır. IDC almazsa dosyayı tarayıcı indirir.
• Oturum açmanız gereken sitelerde kendi oturumunuzla indirir.
• Sayfadaki video ve ses akışlarını bulur, kalite seçtirir.
• Sayfadaki tüm bağlantıları ya da yalnız seçtiklerinizi listeler.
• Sağ tık menüsünden bağlantı, resim ve video indirir.

DENETİM SİZDE
• Hangi dosya türlerinin yakalanacağını ve hangi sitelerin atlanacağını siz seçersiniz.
• Alt tuşuna basarak tıklarsanız indirme tarayıcıda kalır.
• Yakalamayı tümüyle ya da tek bir sitede kapatabilirsiniz.

GİZLİLİK
Veriler yalnız bilgisayarınızdaki IDC uygulamasına gider. Sunucu, hesap, reklam ve kullanım istatistiği yoktur.

Yalnız indirme hakkınız olan içerikleri indirin. Bu eklenti YouTube'da video indirmez ve kopya koruması olan yayınları açmaz.
```

### Ayrıntılı açıklama — İngilizce

```
Hands downloads that start in your browser to the Internet Download Center (IDC) application on your computer. IDC downloads each file over several connections at once and resumes unfinished downloads where they left off.

This extension does not work on its own. First install the free, open source IDC application (Windows and Linux):
https://github.com/fyildirim-debug/internetdownloadcenter/releases/latest

WHAT IT DOES
• Captures the download you click and hands it to IDC. If IDC does not take it, the browser downloads the file.
• Downloads with your own session from sites that require you to be signed in.
• Finds video and audio streams on the page and lets you choose the quality.
• Lists all links on the page, or only the ones you select.
• Downloads links, images and videos from the right-click menu.

YOU ARE IN CONTROL
• Choose which file types are captured and which sites are skipped.
• Hold Alt while clicking to leave a download to the browser.
• Turn capturing off entirely or for a single site.

PRIVACY
Data goes only to the IDC application on your computer. There is no server, account, advertising or analytics.

Only download content you have the right to download. This extension does not download videos from YouTube and does not unlock copy-protected streams.
```

## Gizlilik (Privacy practices)

İnceleyenler için İngilizce yazıldı; olduğu gibi yapıştırın.

**Single purpose**

```
Hands downloads that start in the browser to the Internet Download Center desktop application installed on the same computer, so that the application can download the file.
```

**Permission justifications**

| İzin | Yapıştırılacak metin |
|---|---|
| `downloads` | Detects a download the user started, pauses it while the desktop application decides, and cancels it if the application takes over or resumes it if not. |
| `nativeMessaging` | Passes the download to the Internet Download Center application on the user's computer. This is the core function of the extension. |
| `cookies` | Reads the cookies for the address of the file being downloaded, so the desktop application can download files from sites where the user is signed in. Cookies are sent only to the local application. |
| `webRequest` | Reads the request and response headers (referrer, content type, file name, size) needed to repeat a download in the desktop application and to find media files on the page. Requests are not blocked or modified. |
| `contextMenus` | Adds "Download with IDC" items to the right-click menu for links, images, videos and selected links. |
| `storage` | Stores the extension's settings and the list of sites the user turned off. |
| `alarms` | Periodically refreshes the capture settings from the desktop application and resumes downloads that were left paused. |
| `notifications` | Tells the user when a download could not be handed over, for example when the desktop application is not running. |
| Host permission (`http://*/*`, `https://*/*`) | The user can start a download on any website, so the extension needs to read the cookies, headers and media files of any site on which a download is started, and to show the download button on videos. |

**Remote code:** *No, I am not using remote code.*

**Data usage** — işaretlenecekler:

- [x] Authentication information (indirilen dosyanın çerezleri)
- [x] Web history (indirmenin yapıldığı sayfanın adresi ve başlığı)
- [x] User activity (ağ istekleri; tıklarken Alt, Shift, Ctrl)
- [x] Website content (bağlantılar, medya adresleri)

Kişisel kimlik, sağlık, ödeme, kişisel iletişim ve konum işaretlenmez. Alttaki üç onay kutusunun üçü de işaretlenir.

**Privacy policy URL**

```
https://github.com/fyildirim-debug/internetdownloadcenter/blob/HEAD/docs/GIZLILIK.md
```

## Test bilgileri (Test instructions)

```
The extension works together with a free desktop application. No account is needed.
1. Install Internet Download Center for Windows: https://github.com/fyildirim-debug/internetdownloadcenter/releases/latest (file ending in _x64_setup.exe) and finish the first-run wizard.
2. Restart Chrome. The extension popup should show "Connected to IDC".
3. Click any link to a .zip file. The Chrome download is cancelled and the "Download File Info" window of the application opens.
4. Hold Alt and click the same link: the file is downloaded by Chrome as usual.
```
