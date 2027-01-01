#!/usr/bin/env python3
"""Firefox'ta "her dosyanın nereye kaydedileceğini sor" açıkken çift pencere açılmadığını dener.

Eklenti Marionette ile geçici olarak kurulur (imza gerekmez). tests/e2e/save-prompt.sh ortamında,
FIREFOX=/yol/firefox verilince çalışır.
"""
import json, os, re, shutil, socket, subprocess, sys, time

T, HOME, ROOT, FF = os.environ['WORK'], os.environ['HOME'], os.environ['ROOT'], os.environ['FIREFOX']
MANIFEST = {"name": "com.furkanyildirim.idc", "description": "IDC", "path": f"{ROOT}/target/debug/idc-host", "type": "stdio", "allowed_extensions": ["idc@furkanyildirim.com"]}
d = f"{HOME}/.mozilla/native-messaging-hosts"
os.makedirs(d, exist_ok=True)
json.dump(MANIFEST, open(f"{d}/com.furkanyildirim.idc.json", "w"))
prof = f"{T}/ffprofil"
os.makedirs(prof, exist_ok=True)
open(f"{prof}/user.js", "w").write('''user_pref("browser.download.useDownloadDir", false);
user_pref("browser.download.always_ask_before_handling_new_types", false);
user_pref("browser.aboutwelcome.enabled", false);
user_pref("browser.shell.checkDefaultBrowser", false);
user_pref("datareporting.policy.dataSubmissionEnabled", false);
user_pref("network.proxy.type", 0);
user_pref("marionette.port", 2838);
''')
p = subprocess.Popen([FF, '--marionette', '--remote-allow-system-access', '--profile', prof, '--no-remote'], stdout=open(f"{T}/firefox.log", "w"), stderr=subprocess.STDOUT)


class Marionette:
    def __init__(self, port):
        for _ in range(60):
            try:
                self.s = socket.create_connection(('127.0.0.1', port), 2)
                break
            except OSError:
                time.sleep(0.5)
        self.s.settimeout(60)
        self.buf, self.n = b'', 0
        self.read()

    def read(self):
        while b':' not in self.buf:
            self.buf += self.s.recv(65536)
        n, rest = self.buf.split(b':', 1)
        while len(rest) < int(n):
            rest += self.s.recv(65536)
        self.buf = rest[int(n):]
        return json.loads(rest[:int(n)])

    def __call__(self, cmd, **params):
        self.n += 1
        m = json.dumps([0, self.n, cmd, params]).encode()
        self.s.sendall(str(len(m)).encode() + b':' + m)
        _, _, err, res = self.read()
        if err:
            raise RuntimeError(f"{cmd}: {err.get('message')}")
        return res.get('value', res) if isinstance(res, dict) else res


def titles():
    try:
        ids = subprocess.run(['xdotool', 'search', '--onlyvisible', '--name', '.'], capture_output=True, text=True).stdout.split()
        return [(i, subprocess.run(['xdotool', 'getwindowname', i], capture_output=True, text=True).stdout.strip()) for i in ids]
    except OSError:
        return []


def dialog():
    return next(((i, t) for i, t in titles() if t.startswith('Enter name of file') or t and not re.match(r'^([Xx]fwm4|.*Firefox.*|İndirme .*|Internet Download Center.*)$', t)), None)


def downloaded(name):
    return any(name in f for _, _, f in os.walk(f"{HOME}/Downloads"))


bad = 0
try:
    m = Marionette(2838)
    m('WebDriver:NewSession', capabilities={})
    m('Addon:Install', path=os.environ.get('XPI', f"{ROOT}/extension/build/idc-firefox.xpi"), temporary=True)
    time.sleep(4)
    def idle(stale):
        """Uygulamanın en son ne zaman cevap verdiğini eskitir: 2 dakikadan uzun süredir aranmamış gibi."""
        if stale:
            print(f"   ({stale} sn bekleniyor)")
            time.sleep(stale)

    for name, captured, stale, why in [
        ('file.zip', True, 0, 'normal dosya'),
        ('not.txt', False, 0, 'yakalanmayan tür'),
        ('kucuk.zip', True, int(os.environ.get('STALE', '130')), 'program bir süredir aranmamışken'),
    ]:
        idle(stale)
        m('WebDriver:Navigate', url='http://127.0.0.1:8766/page.html')
        attr = '' if captured else ' download'
        m('WebDriver:ExecuteScript', script=f'''document.body.innerHTML = '<a id="x" href="/{name}"{attr} style="font-size:40px">indir</a>';''', args=[])
        el = m('WebDriver:FindElement', using='css selector', value='#x')
        t0, seen, got = time.time(), None, None
        m('WebDriver:ElementClick', id=next(iter(el.values())))
        while time.time() - t0 < (12 if captured else 5):
            if seen is None and dialog():
                seen = time.time() - t0
            if got is None and downloaded(name):
                got = time.time() - t0
            if got is not None and time.time() - t0 > got + 2.5:
                break
            time.sleep(0.12)
        ok = (seen is None and got is not None) if captured else (seen is not None and got is None)
        bad += not ok
        print(f"{'GEÇTİ' if ok else 'KALDI'}  Firefox {name} ({why}): kaydetme penceresi {'açılmadı' if seen is None else f'{seen:.1f} sn'}; IDC {'indirmedi' if got is None else f'{got:.1f} sn'}", flush=True)
        if os.environ.get('SHOT'):
            print('   pencereler:', ' | '.join(t for _, t in titles()))
        w = dialog()
        if w:
            subprocess.run(['xdotool', 'windowactivate', '--sync', w[0], 'key', 'Escape'])
            time.sleep(0.8)
finally:
    p.terminate()
sys.exit(1 if bad else 0)
