# Opens the real APK on an emulator and uses it like a person would: python3 test/android.py OmniTill.apk
import json, re, subprocess, sys, time, urllib.request, xml.etree.ElementTree as ET
import websocket  # pip install websocket-client

PKG = 'app.omnitill'
def adb(*a, check=True):
    r = subprocess.run(['adb', *a], capture_output=True, text=True, timeout=120)
    if check and r.returncode: raise Exception(f'adb {a}: {r.stdout}{r.stderr}')
    return r.stdout
def screen():
    """Every visible text with the middle of its box."""
    for _ in range(5):
        adb('shell', 'uiautomator', 'dump', '/sdcard/w.xml', check=False)
        try: root = ET.fromstring(adb('shell', 'cat', '/sdcard/w.xml', check=False))
        except ET.ParseError: time.sleep(1); continue
        out = []; top = 0
        for n in root.iter('node'):
            t = n.get('text') or n.get('content-desc'); b = [int(x) for x in re.findall(r'\d+', n.get('bounds', ''))]
            if (t or 'EditText' in n.get('class', '')) and len(b) == 4: out.append((t, (b[0] + b[2]) // 2, (b[1] + b[3]) // 2, n.get('class', ''), n.get('package')))
            if 'WebView' in n.get('class', '') and len(b) == 4: top = b[1]
        if {t[0] for t in out} <= {'OmniTill'}:
            try: return out + page(top)     # the tool sometimes sees nothing inside a WebView, so ask the page itself
            except Exception: pass
        return out
    return []
PAGE = '''JSON.stringify([...document.body.querySelectorAll('*')].map(e => {
  const r = e.getBoundingClientRect(), field = /^(INPUT|TEXTAREA|SELECT)$/.test(e.tagName), d = devicePixelRatio;
  const text = [...e.childNodes].filter(n => n.nodeType == 3).map(n => n.data).join('').trim();
  return [text, (r.left + r.width / 2) * d, (r.top + r.height / 2) * d, field ? 'EditText' : e.tagName, r.width * r.height > 0 && (field || !!text)];
}).filter(x => x[4]))'''
def page(top):
    pid = adb('shell', 'pidof', PKG).strip(); adb('forward', 'tcp:9333', f'localabstract:webview_devtools_remote_{pid}')
    tabs = json.load(urllib.request.urlopen('http://127.0.0.1:9333/json', timeout=10))
    ws = websocket.create_connection(next(t for t in tabs if 'index.html' in t['url'])['webSocketDebuggerUrl'], timeout=10, suppress_origin=True)
    try:
        ws.send(json.dumps({'id': 1, 'method': 'Runtime.evaluate', 'params': {'expression': PAGE, 'returnByValue': True}}))
        while True:
            m = json.loads(ws.recv())
            if m.get('id') == 1: break
    finally: ws.close()
    return [(t, int(x), int(y) + top, kind, PKG) for t, x, y, kind, _ in json.loads(m['result']['result']['value'])]
def find(text, seconds=40):
    end = time.time() + seconds
    while time.time() < end:
        s = screen()
        for t in s:
            if text.lower() in t[0].lower(): return t
        for t in s:     # emulators sometimes complain about their own launcher
            if t[0] in ('Wait', 'Close app') and any("isn't responding" in x[0] for x in s): tap(t)
        time.sleep(1)
    raise Exception(f'"{text}" is not on the screen. There is: {[t[0] for t in screen()][:25]}')
def colours():
    """A drawn page has many colours, an empty one only a few."""
    raw = subprocess.run(['adb', 'exec-out', 'screencap'], capture_output=True, timeout=60).stdout[16:]
    seen = {}
    for i in range(0, len(raw) - 4, 4): seen[raw[i:i + 3]] = seen.get(raw[i:i + 3], 0) + 1
    top = sorted(seen.items(), key=lambda x: -x[1])[:5]
    return len(seen), [(k.hex(), round(v * 400 / len(raw), 1)) for k, v in top]
def tap(t): adb('shell', 'input', 'tap', str(t[1]), str(t[2])); time.sleep(1)
def in_front(): return PKG in adb('shell', 'dumpsys activity activities | grep -E "ResumedActivity" || true')
def start(): adb('shell', 'am', 'start', '-W', '-n', f'{PKG}/.MainActivity')

done = 0
def step(name, fn):
    global done
    try: fn()
    except Exception as e:
        print('FAIL', name, '::', e); adb('shell', 'screencap', '-p', '/sdcard/f.png', check=False); adb('pull', '/sdcard/f.png', 'android-failure.png', check=False)
        print('colours on screen:', colours())
        log = adb('logcat', '-d', '-b', 'main,system,crash,events', check=False).splitlines()
        print('\n'.join([l[:260] for l in log if PKG in l or 'FATAL' in l or ' F DEBUG' in l or 'lowmemorykiller' in l][-70:])); sys.exit(1)
    done += 1; print('PASS', name, flush=True)

def need(ok, why):
    if not ok: raise Exception(why)

adb('install', '-r', sys.argv[1]); adb('logcat', '-c', check=False)
# Google services restart on a fresh emulator, and Android then closes every app that was using them.
adb('shell', 'pm', 'disable-user', '--user', '0', 'com.google.android.gms', check=False); time.sleep(3)
print('WebView:', adb('shell', 'dumpsys webviewupdate | grep "Current WebView package" || true').strip())
def opens():
    # The tool that reads the screen sometimes sees nothing inside a WebView. Starting again cures it.
    for last in (False, False, True):
        start()
        try: return find('Sign in to continue', 25)
        except Exception:
            if last: raise
            print('     trying again, colours on screen:', colours()); adb('shell', 'am', 'force-stop', PKG)
step('opens on the sign-in page', opens)
def forms():
    tap(find('Create account')); find('Your name', 10); tap(find('I have an account')); find('Sign in to continue', 10)
    tap(find('Use another database')); find('Connect to your database', 10)
step('buttons and pages work', forms)
def refuses():
    f = [t for t in screen() if 'EditText' in t[3]]; need(len(f) >= 1, f'no fields: {screen()}')
    tap(f[0]); adb('shell', 'input', 'text', 'http://example.com'); adb('shell', 'input', 'keyevent', '61'); adb('shell', 'input', 'text', 'abc'); adb('shell', 'input', 'keyevent', '66')
    find('Use the https:// address', 15)
step('typing works and a wrong address is refused', refuses)
def rotates():
    adb('shell', 'settings', 'put', 'system', 'accelerometer_rotation', '0'); adb('shell', 'settings', 'put', 'system', 'user_rotation', '1'); time.sleep(3); find('Connect to your database')
    adb('shell', 'settings', 'put', 'system', 'user_rotation', '0'); time.sleep(3); find('Connect to your database')
step('turning the phone keeps the page', rotates)
def back():
    for _ in range(3):      # the first press may only close the keyboard
        adb('shell', 'input', 'keyevent', '4'); time.sleep(2)
        if not in_front(): break
    need(not in_front(), 'still in front'); start(); time.sleep(1); need(in_front(), 'did not come back')
step('back leaves the app, opening it again returns', back)
def offline():
    adb('shell', 'am', 'force-stop', PKG); adb('shell', 'svc', 'wifi', 'disable', check=False); adb('shell', 'svc', 'data', 'disable', check=False); time.sleep(2)
    opens(); adb('shell', 'svc', 'wifi', 'enable', check=False); adb('shell', 'svc', 'data', 'enable', check=False)
step('opens without a connection', offline)
def drawn(): n = colours(); print('    ', n); need(n[0] > 20, f'the page looks empty: {n}')
step('the page is drawn', drawn)
def phone_is_dark(): return ' night ' in adb('shell', 'dumpsys activity activities | grep -m1 -i "GlobalConfig" || true').replace(',', ' ')
def light():
    adb('root', check=False); adb('wait-for-device')    # Android 10 takes the next command only from root
    for night, back in [('yes', '0c0c0d'), ('no', 'f2f2f0')] * 3:
        said = adb('shell', 'cmd', 'uimode', 'night', night).strip()
        for _ in range(20):
            time.sleep(1); n = colours()
            if n[1][0][0] == back and n[0] > 20: break
        need(n[1][0][0] == back and n[0] > 20, f'night mode {night} ({said}), phone dark: {phone_is_dark()}, shows {n}\n' + adb('shell', 'dumpsys uimode; dumpsys activity activities | grep -i GlobalConfig; logcat -d | grep -i uimode | tail -5', check=False))
        need(in_front(), 'the app is gone')
step('follows light and dark', light)
step('no crash', lambda: need(PKG not in adb('logcat', '-d', '-s', 'AndroidRuntime:E', check=False), 'crashed'))
adb('shell', 'screencap', '-p', '/sdcard/o.png'); adb('pull', '/sdcard/o.png', 'android-screen.png')
print(f'{done}/{done} passed')
