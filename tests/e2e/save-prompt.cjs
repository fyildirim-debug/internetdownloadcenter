// "İndirmeden önce her dosyanın kaydedileceği yeri sor" açıkken tarayıcının kaydetme penceresi
// IDC'nin yakaladığı indirmelerde görünmemeli. tests/e2e/save-prompt.sh ile çalıştırın.
// Playwright indirme penceresini kendisi bastırdığı için Chromium doğrudan başlatılır (CDP).
const { spawn, execFileSync } = require('child_process');
const fs = require('fs'), path = require('path');
const T = process.env.WORK, HOME = process.env.HOME, ROOT = path.resolve(__dirname, '../..');
const EXT = path.join(ROOT, 'extension/build/chromium');
const ID = 'khmbnekbmjoegchdepkfehmenkbfmbpd';
const ONLY = (process.env.ONLY || '').split(',').filter(Boolean);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const windows = () => {
  try {
    return execFileSync('xdotool', ['search', '--onlyvisible', '--name', '.'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] })
      .split('\n').filter(Boolean)
      .map((id) => { try { return { id, name: execFileSync('xdotool', ['getwindowname', id], { encoding: 'utf8' }).trim() }; } catch { return { id, name: '' }; } });
  } catch { return []; }
};
// Pencerenin başlığı masaüstüne göre değişir; tarayıcı ve IDC dışındaki ilk pencere odur.
const dialog = () => windows().find((w) => w.name && !/^(Xfwm4|xfwm4|.*Chrom(e|ium).*|İndirme .*|Internet Download Center.*)$/.test(w.name));
function find(dir, name) {
  if (!fs.existsSync(dir)) return null;
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) { const r = find(p, name); if (r) return r; } else if (e.name === name) return p;
  }
  return null;
}
const ipc = () => JSON.parse(fs.readFileSync(path.join(HOME, '.config/internet-download-center/ipc.json'), 'utf8'));
async function cdp(wsUrl) {
  const ws = new WebSocket(wsUrl);
  await new Promise((r, j) => { ws.onopen = r; ws.onerror = j; });
  let n = 0; const wait = new Map();
  ws.onmessage = (m) => { const d = JSON.parse(m.data); if (wait.has(d.id)) { wait.get(d.id)(d.result); wait.delete(d.id); } };
  const call = (method, params) => new Promise((r) => { const id = ++n; wait.set(id, r); ws.send(JSON.stringify({ id, method, params })); });
  return {
    call,
    run: (expression) => call('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }).then((r) => r.result && r.result.value),
    // Gerçek fare tıklaması: Chrome, kullanıcı hareketi olmadan art arda indirmeyi engeller.
    async click(x, y) { for (const type of ['mousePressed', 'mouseReleased']) await call('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 }); },
    close: () => ws.close(),
  };
}
(async () => {
  const udd = path.join(T, 'profil');
  fs.mkdirSync(path.join(udd, 'Default'), { recursive: true });
  fs.mkdirSync(path.join(udd, 'NativeMessagingHosts'), { recursive: true });
  fs.mkdirSync(path.join(T, 'tarayici'), { recursive: true });
  fs.writeFileSync(path.join(udd, 'Default/Preferences'), JSON.stringify({ download: { prompt_for_download: true, default_directory: path.join(T, 'tarayici') } }));
  fs.copyFileSync(path.join(HOME, '.config/chromium/NativeMessagingHosts/com.furkanyildirim.idc.json'), path.join(udd, 'NativeMessagingHosts/com.furkanyildirim.idc.json'));
  const exe = process.env.CHROME || require(process.env.PLAYWRIGHT_MODULE || '/opt/node22/lib/node_modules/playwright').chromium.executablePath();
  const br = spawn(exe, [`--user-data-dir=${udd}`, '--remote-debugging-port=9333', `--disable-extensions-except=${EXT}`, `--load-extension=${EXT}`, '--no-first-run', '--no-sandbox', '--no-default-browser-check', '--window-size=900,600', '--no-proxy-server', 'http://127.0.0.1:8766/page.html'], { stdio: 'ignore' });
  let bad = 0;
  try {
    let list = [];
    for (let i = 0; i < 40 && !(list.some((t) => t.url.includes('/page.html')) && list.some((t) => t.type === 'service_worker' && t.url.includes(ID))); i++) {
      await sleep(500);
      list = await fetch('http://127.0.0.1:9333/json').then((r) => r.json()).catch(() => []);
    }
    const page = await cdp(list.find((t) => t.url.includes('/page.html')).webSocketDebuggerUrl);
    const sw = await cdp(list.find((t) => t.type === 'service_worker' && t.url.includes(ID)).webSocketDebuggerUrl);
    await sleep(2500);
    console.log('uygulama bağlı:', await sw.run('chrome.storage.local.get("appOk").then(x => x.appOk)'));
    // [ad, IDC almalı mı, en çok bekleme sn, açıklama]
    const cases = [
      ['file.zip', true, 8, 'normal dosya'],
      ['kucuk.zip', true, 8, 'çok küçük dosya'],
      ['once.zip', false, 12, 'IDC reddeder, tarayıcı indirir'],
      ['not.txt', false, 5, 'yakalanmayan tür'],
      ['soguk.zip', true, 25, 'IDC kapalıyken'],
      ['slow.zip', true, 32, 'IDC geç cevap verir'],
      ['gec.zip', false, 25, 'IDC 14,5 sn sonra reddeder, tarayıcı yeniden indirir'],
    ].filter((c) => !ONLY.length || ONLY.includes(c[0]));
    for (const [name, captured, sec, why] of cases) {
      if (name === 'soguk.zip') { process.kill(ipc().pid); await sleep(1500); }
      // Geç ret gerçek sunucuyla güvenilir üretilemez; uygulamanın cevabı taklit edilir.
      if (name === 'gec.zip') await sw.run(`send = async () => { await new Promise((r) => setTimeout(r, 14500)); return { type: 'rejected', reason: 'blocked' }; }; 1`);
      const t0 = Date.now(); let seen = null, got = null;
await page.run(`document.body.innerHTML = '<a href="/${name}" style="position:fixed;left:20px;top:20px;font-size:40px">indir</a>'`);
      await sleep(300); await page.click(50, 45);
      while (Date.now() - t0 < sec * 1000) {
        const d = dialog();
        if (d && seen == null) { seen = Date.now() - t0; if (!captured) break; }
        if (got == null && find(path.join(HOME, 'Downloads'), name)) { got = Date.now() - t0; }
        if (got != null && Date.now() - t0 > got + 2500) break;
        await sleep(120);
      }
      const ok = captured ? seen == null && got != null : seen != null && got == null;
      if (!ok) bad++;
      console.log(`${ok ? 'GEÇTİ' : 'KALDI'}  ${name} (${why}): tarayıcının kaydetme penceresi ${seen == null ? 'açılmadı' : (seen / 1000).toFixed(1) + ' sn'}; IDC ${got == null ? 'indirmedi' : (got / 1000).toFixed(1) + ' sn'}`);
      if (process.env.SHOT) { console.log('   pencereler:', windows().map((w) => w.name).join(' | ')); try { execFileSync('import', ['-window', 'root', path.join(T, name + '.png')]); } catch { /* ekran görüntüsü yok */ } }
      const d = dialog();
      if (d) {
        execFileSync('xdotool', ['windowactivate', d.id, 'key', '--window', d.id, 'Escape']); await sleep(800);
        if (dialog()) { execFileSync('xdotool', ['key', 'Escape']); await sleep(800); }
      }
    }
    const items = await sw.run('chrome.downloads.search({}).then(l => l.map(i => i.url.split("/").pop() + ":" + i.state + (i.paused ? ":duraklı" : "")).join(", "))');
    console.log('tarayıcının indirme listesi:', items || '(boş)');
    page.close(); sw.close();
  } finally { br.kill(); try { process.kill(ipc().pid); } catch { /* zaten kapalı */ } }
  console.log(bad ? `${bad} senaryo kaldı` : 'hepsi geçti');
  process.exit(bad ? 1 : 0);
})().catch((e) => { console.error(e); process.exit(1); });
