// Chrome Web Mağazası paketi: indirme ve akış yakalama çalışmalı, YouTube'da hiçbir özellik çalışmamalı.
// TEST=store.cjs tests/e2e/save-prompt.sh ile çalıştırın. www.youtube.com yerel sunucuya yönlendirilir.
let pw; try { pw = require('playwright'); } catch { pw = require(process.env.PLAYWRIGHT_MODULE || '/opt/node22/lib/node_modules/playwright'); }
const { execFileSync } = require('child_process');
const fs = require('fs'), path = require('path'), crypto = require('crypto'), https = require('https'), http = require('http');
const T = process.env.WORK, HOME = process.env.HOME, ROOT = path.resolve(__dirname, '../..');
const EXT = path.join(ROOT, 'extension/build/chromium-store');
// `key` olmayan paketlenmemiş eklentinin kimliği klasör yolundan türetilir.
const ID = [...crypto.createHash('sha256').update(EXT).digest('hex').slice(0, 32)].map((c) => String.fromCharCode(97 + parseInt(c, 16))).join('');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const find = (d, n) => fs.existsSync(d) && fs.readdirSync(d, { recursive: true }).some((f) => path.basename(String(f)) === n);
let bad = 0;
const check = (ok, name, extra = '') => { if (!ok) bad++; console.log(`${ok ? 'GEÇTİ' : 'KALDI'}  ${name}${extra ? ' — ' + extra : ''}`); };
(async () => {
  const udd = path.join(T, 'magaza-profil');
  fs.mkdirSync(path.join(udd, 'NativeMessagingHosts'), { recursive: true });
  const host = JSON.parse(fs.readFileSync(path.join(HOME, '.config/chromium/NativeMessagingHosts/com.furkanyildirim.idc.json')));
  host.allowed_origins = [`chrome-extension://${ID}/`];
  fs.writeFileSync(path.join(udd, 'NativeMessagingHosts/com.furkanyildirim.idc.json'), JSON.stringify(host));
  // Üç kaliteli HLS akışı ve oynatılabilir bir video.
  const web = path.join(T, 'web'); fs.mkdirSync(web, { recursive: true });
  const ff = (...a) => execFileSync('ffmpeg', ['-v', 'error', '-y', ...a], { cwd: web });
  ff('-f', 'lavfi', '-i', 'testsrc2=s=640x360:d=4', '-f', 'lavfi', '-i', 'sine=440:d=4', '-c:v', 'libvpx', '-b:v', '600k', '-c:a', 'libvorbis', 'v.webm');
  let master = '#EXTM3U\n';
  for (const [h, w, b] of [[360, 640, 500000], [720, 1280, 1500000], [1080, 1920, 3000000]]) {
    ff('-f', 'lavfi', '-i', `testsrc2=s=${w}x${h}:d=4`, '-f', 'lavfi', '-i', 'sine=440:d=4', '-c:v', 'libx264', '-preset', 'ultrafast', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-hls_list_size', '0', `${h}.m3u8`);
    master += `#EXT-X-STREAM-INF:BANDWIDTH=${b},RESOLUTION=${w}x${h},CODECS="avc1.640028,mp4a.40.2"\n${h}.m3u8\n`;
  }
  fs.writeFileSync(path.join(web, 'master.m3u8'), master);
  const types = { '.html': 'text/html; charset=utf-8', '.m3u8': 'application/vnd.apple.mpegurl', '.webm': 'video/webm', '.ts': 'video/mp2t' };
  const html = '<!doctype html><meta charset=utf-8><title>Deneme videosu</title><body style="margin:40px"><video src="/v.webm" width=640 height=360 muted loop autoplay></video><script>fetch("/master.m3u8")</script>';
  const serve = (q, r) => {
    const u = q.url.split('?')[0], f = path.join(web, path.basename(u));
    if (!fs.existsSync(f) || u === '/') { r.writeHead(200, { 'Content-Type': types['.html'] }); return r.end(html); }
    const b = fs.readFileSync(f); r.writeHead(200, { 'Content-Type': types[path.extname(f)], 'Content-Length': b.length }); r.end(b);
  };
  execFileSync('openssl', ['req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-keyout', `${T}/k.pem`, '-out', `${T}/c.pem`, '-days', '2', '-subj', '/CN=www.youtube.com'], { stdio: 'ignore' });
  http.createServer(serve).listen(8770, '127.0.0.1');
  https.createServer({ key: fs.readFileSync(`${T}/k.pem`), cert: fs.readFileSync(`${T}/c.pem`) }, serve).listen(8771, '127.0.0.1');
  const ctx = await pw.chromium.launchPersistentContext(udd, {
    headless: false, downloadsPath: path.join(T, 'tarayici'), viewport: { width: 900, height: 600 }, ignoreHTTPSErrors: true,
    args: [`--disable-extensions-except=${EXT}`, `--load-extension=${EXT}`, '--no-proxy-server', '--ignore-certificate-errors', '--host-resolver-rules=MAP www.youtube.com:443 127.0.0.1:8771'],
  });
  try {
    let [sw] = ctx.serviceWorkers(); if (!sw) sw = await ctx.waitForEvent('serviceworker', { timeout: 15000 });
    await sleep(3000);
    check(new URL(sw.url()).host === ID, 'kimlik', ID);
    check((await sw.evaluate(() => chrome.storage.local.get('appOk'))).appOk === true, 'uygulamaya bağlandı');
    const page = await ctx.newPage();
    await page.goto('http://127.0.0.1:8766/page.html'); await page.click('#a');
    for (let i = 0; i < 20 && !find(path.join(HOME, 'Downloads'), 'file.zip'); i++) await sleep(500);
    check(find(path.join(HOME, 'Downloads'), 'file.zip'), 'dosya indirmesi IDC\'ye geçti');
    const tabOf = (u) => sw.evaluate(async (u) => (await chrome.tabs.query({})).find((t) => (t.url || '').startsWith(u))?.id, u);
    const status = async (u) => sw.evaluate(async (id) => handleMessage({ cmd: 'status', tabId: id }, {}), await tabOf(u));
    const panel = async () => { await page.mouse.move(200, 200); await sleep(300); await page.mouse.move(320, 240); await sleep(1500); return page.evaluate(() => [...document.querySelectorAll('*')].some((e) => e !== document.body && /idc/i.test(e.id + e.tagName + e.className))); };
    await page.goto('http://127.0.0.1:8770/izle'); await sleep(1200);
    const s1 = await status('http://127.0.0.1:8770/');
    check(s1.host === '127.0.0.1' && s1.hostPerm, '`tabs` izni olmadan sekme adresi okunuyor', s1.pageUrl);
    check(s1.media.some((m) => m.kind === 'hls'), 'akış algılandı');
    check(!s1.canProbe, 'bilinmeyen sitede "sayfayı yokla" düğmesi kapalı');
    check(await panel(), 'video üstünde panel çıkıyor');
    const q = await sw.evaluate(async (id) => handleMessage({ cmd: 'probe', tabId: id, pageUrl: 'http://127.0.0.1:8770/izle', mediaUrl: 'http://127.0.0.1:8770/master.m3u8' }, {}), await tabOf('http://127.0.0.1:8770/'));
    check(q.probe && q.probe.formats.filter((f) => f.height).length === 3, 'kalite listesi', q.probe ? q.probe.formats.map((f) => f.label).join(', ') : JSON.stringify(q));
    await page.goto('https://www.youtube.com/watch?v=deneme'); await sleep(1200);
    check((await page.title()) === 'Deneme videosu', 'sahte YouTube sayfası açıldı');
    const s2 = await status('https://www.youtube.com/');
    check(s2.siteBlocked && !s2.canProbe && !s2.media.length, 'YouTube: açılır pencere kapalı, medya listesi boş');
    check(!(await panel()), 'YouTube: video üstünde panel çıkmıyor');
    const yt = 'https://www.youtube.com/watch?v=deneme';
    const r = await sw.evaluate(async (u) => { const r = []; for (const m of [{ cmd: 'probe', pageUrl: u }, { cmd: 'mediaDownload', pageUrl: u }, { cmd: 'downloadUrl', url: 'https://r1.googlevideo.com/videoplayback?id=1' }, { cmd: 'downloadUrl', url: 'https://youtu.be/deneme' }]) { const x = await handleMessage(m, {}); r.push(x.error || x.reason || x.type); } return r; }, yt);
    check(r.length === 4 && r.every((x) => x === 'unsupported' || /support|destek/.test(x)), 'YouTube: bütün istekler reddediliyor', r.join(' | '));
    const pop = await ctx.newPage(); await pop.goto(`chrome-extension://${ID}/popup/popup.html?tabId=${await tabOf('https://www.youtube.com/')}`); await sleep(1500);
    check((await pop.isHidden('#probePage')) && /support|destek/.test(await pop.textContent('#mediaEmpty')), 'YouTube: açılır pencere nedenini yazıyor', await pop.textContent('#mediaEmpty'));
  } finally { await ctx.close(); }
  console.log(bad ? `${bad} deneme kaldı` : 'hepsi geçti'); process.exit(bad ? 1 : 0);
})().catch((e) => { console.error(e); process.exit(1); });
