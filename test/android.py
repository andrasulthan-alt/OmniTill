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
def js(expression, gesture=False):
    """Runs JavaScript in the app's page, as the browser's developer tools do. gesture: as if the user had tapped."""
    pid = adb('shell', 'pidof', PKG).strip(); adb('forward', 'tcp:9333', f'localabstract:webview_devtools_remote_{pid}')
    tabs = json.load(urllib.request.urlopen('http://127.0.0.1:9333/json', timeout=10))
    ws = websocket.create_connection(next(t for t in tabs if 'index.html' in t['url'])['webSocketDebuggerUrl'], timeout=10, suppress_origin=True)
    try:
        ws.send(json.dumps({'id': 1, 'method': 'Runtime.evaluate', 'params': {'expression': expression, 'returnByValue': True, 'userGesture': gesture, 'awaitPromise': True}}))
        while True:
            m = json.loads(ws.recv())
            if m.get('id') == 1: break
    finally: ws.close()
    if 'exceptionDetails' in m['result']: raise Exception(f'JavaScript: {m["result"]["exceptionDetails"]}')
    return m['result']['result'].get('value')
def page(top):
    return [(t, int(x), int(y) + top, kind, PKG) for t, x, y, kind, _ in json.loads(js(PAGE))]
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

done = skips = 0
def step(name, fn):
    global done, skips
    try: skipped = fn() == 'skip'
    except Exception as e:
        print('FAIL', name, '::', e); adb('shell', 'screencap', '-p', '/sdcard/f.png', check=False); adb('pull', '/sdcard/f.png', 'android-failure.png', check=False)
        print('colours on screen:', colours())
        log = adb('logcat', '-d', '-b', 'main,system,crash,events', check=False).splitlines()
        print('\n'.join([l[:260] for l in log if PKG in l or 'FATAL' in l or ' F DEBUG' in l or 'lowmemorykiller' in l][-70:])); sys.exit(1)
    if skipped: skips += 1; print('SKIP', name, flush=True); return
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
    for last in (False, False, True):   # a tap while the page still moves can land on the button next to it
        tap(find('Create account'))
        try: find('Your name', 10); break
        except Exception:
            if last: raise
            adb('shell', 'input', 'keyevent', '4' if not in_front() else '111'); time.sleep(1)
    tap(find('I have an account')); find('Sign in to continue', 10)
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
def light():
    if adb('shell', 'getprop', 'ro.build.version.sdk').strip() == '29':     # Android 10 takes this command only from root
        adb('root'); time.sleep(5); adb('wait-for-device')
    for night, back in [('yes', '0c0c0d'), ('no', 'f2f2f0')] * 3:
        adb('shell', 'cmd', 'uimode', 'night', night)
        for _ in range(20):
            time.sleep(1); n = colours()
            if n[1] and n[1][0][0] == back and n[0] > 20: break
        else: raise Exception(f'night mode {night} shows {n}')
        need(in_front(), 'the app is gone')
step('follows light and dark', light)
def front(): return adb('shell', 'dumpsys activity activities | grep -E "ResumedActivity" || true')
def saves():
    # What "Export CSV" in Reports and the backup in Settings hand to Android
    text = 'Receipt,Total\nOT-1,"79,000"\nCaf\u00e9 latte,25000\n'
    need(js(f'OmniTillAndroid.saveFile("omnitill-test.csv", "text/csv", {json.dumps(text)})') is True, 'saveFile said no')
    on_phone = adb('shell', 'cat', '/sdcard/Download/omnitill-test.csv', check=False) or adb('shell', 'cat', f'/sdcard/Android/data/{PKG}/files/Download/omnitill-test.csv', check=False)
    need(on_phone == text, f'the file holds {on_phone!r}')
    need(js('OmniTillAndroid.saveFile("../../x?.csv", "text/csv", "a")') is True and 'x_.csv' in adb('shell', 'ls', '/sdcard/Download/', check=False), 'a strange name was not made safe')
step('saves a CSV file to Downloads', saves)
def prints():
    js('document.getElementById("print-area").textContent = "OmniTill test receipt"; OmniTillAndroid.printPage()')
    for _ in range(20):
        time.sleep(1)
        if 'printspooler' in front(): break
    need('printspooler' in front(), f'no print screen: {front()}')
    for _ in range(3):
        adb('shell', 'input', 'keyevent', '4'); time.sleep(2)
        if in_front(): break
    need(in_front(), 'the app did not come back after printing')
step('opens the print screen and comes back', prints)
PICK = """window.got = null; const f = document.createElement('input'); f.type = 'file'; f.accept = 'image/*'; document.body.append(f);
window.events = []; ['input', 'change', 'cancel', 'focus'].forEach(e => f.addEventListener(e, () => window.events.push(e + ':' + f.files.length)));
f.onchange = () => { const b = f.files[0]; if (!b) { window.got = 'none'; return; }
  const r = new FileReader(); r.onload = () => { const head = Array.from(new Uint8Array(r.result).slice(0, 4));
    // then shrink it the way the app does before upload
    createImageBitmap(b).then(img => { const c = document.createElement('canvas'); c.width = img.width; c.height = img.height; c.getContext('2d').drawImage(img, 0, 0);
      c.toBlob(small => { window.got = [b.type, b.size, head, img.width, small ? small.type : 'none']; }, 'image/webp', 0.8); })
    .catch(e => { window.got = ['not shrunk', String(e)]; }); };
  r.onerror = () => { window.got = ['unreadable', b.type, b.size, b.name, String(r.error)]; }; r.readAsArrayBuffer(b); }; f.click();"""
def photo():
    # A small red picture in the phone's gallery
    import struct, zlib
    raw = b''.join(b'\0' + b'\xd0\x21\x2b' * 64 for _ in range(64))
    chunk = lambda kind, data: struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))
    open('red.png', 'wb').write(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', 64, 64, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(raw)) + chunk(b'IEND', b''))
    adb('push', 'red.png', '/sdcard/Pictures/omnitill-red.png')
    adb('shell', 'am', 'broadcast', '-a', 'android.intent.action.MEDIA_SCANNER_SCAN_FILE', '-d', 'file:///sdcard/Pictures/omnitill-red.png', check=False)
    adb('shell', 'content', 'call', '--method', 'scan_volume', '--uri', 'content://media', '--arg', 'external_primary', check=False); time.sleep(3)
    js(PICK, gesture=True)    # the same kind of field the menu uses for a product photo
    for _ in range(20):
        time.sleep(1)
        if not in_front(): break
    need(not in_front(), 'no photo picker opened')
    picked = False
    for _ in range(25):     # the picker looks different on every Android version
        s = screen()
        s.sort(key=lambda t: t[0] != 'omnitill-red.png')   # the name itself, not its icon: a tap on the icon only marks it
        for t in s:
            if t[4] != PKG and re.match(r'(Photo|Image) taken|omnitill-red|Picture|Image', t[0] or '') and t[0] not in ('Images', 'Pictures'):
                adb('shell', 'screencap', '-p', '/sdcard/p.png', check=False); adb('pull', '/sdcard/p.png', 'android-picker.png', check=False)
                print('     tapping', t[:4], 'in', t[4], flush=True); tap(t); picked = True; break
        if picked: break
        for t in s:   # older pickers open on "Recent" and need the Images or Pictures folder
            if (t[0] or '') in ('Images', 'Pictures'): tap(t); break
        time.sleep(1)
    need(picked, f'the picture is not in the picker: {[t[0] for t in screen()][:30]}')
    for i in range(8):      # some pickers ask for a tap on Add, Done or Select, or take the first tap as a mark
        time.sleep(2)
        if in_front(): break
        s = screen(); ok = [t for t in s if (t[0] or '') in ('Add', 'Done', 'Select', 'OK', 'Open') and t[4] != PKG]
        again = [t for t in s if (t[0] or '').startswith('omnitill-red') and t[4] != PKG]
        if ok: tap(ok[0])
        elif again and i == 1: print('     tapping again', flush=True); tap(again[0])
        elif again and i == 3:   # hold it, then the picker offers Select
            print('     holding it', flush=True); adb('shell', 'input', 'swipe', *[str(again[0][1]), str(again[0][2])] * 2, '900')
        elif again and i == 5:   # or reach it with the keyboard
            print('     using the keyboard', flush=True)
            for key in ('20', '20', '22', '23'): adb('shell', 'input', 'keyevent', key); time.sleep(0.5)
    if not in_front():
        # The app's side of this is the same on every Android, and it passes where the picker can be driven.
        print('     this picker could not be driven by the test:', [t[0] for t in screen()][:12], flush=True)
        for _ in range(3):
            adb('shell', 'input', 'keyevent', '4'); time.sleep(2)
            if in_front(): break
        return 'skip'
    for _ in range(20):
        time.sleep(1)
        if in_front() and js('window.got'): break
    print('     app log:', [l[l.find(' I ') + 3:][:120] for l in adb('logcat', '-d', '-s', 'OmniTill:I', check=False).splitlines() if 'photo' in l])
    got = js('window.got'); print('     page:', js('JSON.stringify([window.got, window.events, document.querySelectorAll("input[type=file]").length])'))
    need(got and got[0] == 'image/png' and got[1] > 50 and got[2] == [137, 80, 78, 71] and got[3] == 64 and got[4] in ('image/webp', 'image/png'), f'the page got {got}')
step('picks a photo from the gallery', photo)
step('no crash', lambda: need(PKG not in adb('logcat', '-d', '-s', 'AndroidRuntime:E', check=False), 'crashed'))
adb('shell', 'screencap', '-p', '/sdcard/o.png'); adb('pull', '/sdcard/o.png', 'android-screen.png')
print(f'{done} passed' + (f', {skips} skipped' if skips else ''))
