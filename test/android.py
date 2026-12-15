# Opens the real APK on an emulator and uses it like a person would: python3 test/android.py OmniTill.apk
import re, subprocess, sys, time, xml.etree.ElementTree as ET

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
        out = []
        for n in root.iter('node'):
            t = n.get('text') or n.get('content-desc'); b = [int(x) for x in re.findall(r'\d+', n.get('bounds', ''))]
            if (t or 'EditText' in n.get('class', '')) and len(b) == 4: out.append((t, (b[0] + b[2]) // 2, (b[1] + b[3]) // 2, n.get('class', ''), n.get('package')))
        return out
    return []
class Blind(Exception):
    """The page is drawn, but the tool that reads the screen sees nothing inside it. Emulators do that now and then."""
def find(text, seconds=40):
    end = time.time() + seconds; unseen = 0
    while time.time() < end:
        s = screen()
        unseen = unseen + 1 if in_front() and {t[0] for t in s} <= {'OmniTill'} else 0
        if unseen > 5 and colours()[0] > 20: raise Blind('the screen reader sees nothing')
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
def opens(): start(); find('Sign in to continue')
def forms():
    tap(find('Create account')); find('Your name', 10); tap(find('I have an account')); find('Sign in to continue', 10)
    tap(find('Use another database')); find('Connect to your database', 10)
def refuses():
    f = [t for t in screen() if 'EditText' in t[3]]; need(len(f) >= 1, f'no fields: {screen()}')
    tap(f[0]); adb('shell', 'input', 'text', 'http://example.com'); adb('shell', 'input', 'keyevent', '61'); adb('shell', 'input', 'text', 'abc'); adb('shell', 'input', 'keyevent', '66')
    find('Use the https:// address', 15)
def rotates():
    adb('shell', 'settings', 'put', 'system', 'accelerometer_rotation', '0'); adb('shell', 'settings', 'put', 'system', 'user_rotation', '1'); time.sleep(3); find('Connect to your database')
    adb('shell', 'settings', 'put', 'system', 'user_rotation', '0'); time.sleep(3); find('Connect to your database')
def visit(steps):
    """One visit to the app. When the screen reader goes blind, the visit starts again from a closed app."""
    for last in (False, False, False, True):
        seen = []
        try:
            for name, fn in steps: fn(); seen.append(name)
        except Blind as e:
            if not last: print('     starting again:', e, 'after', seen, flush=True); adb('shell', 'am', 'force-stop', PKG); time.sleep(2); continue
            def blind(): raise e
            return step(steps[len(seen)][0], blind)
        except Exception as e:
            def failed(e=e): raise e
            for name in seen: step(name, lambda: None)
            return step(steps[len(seen)][0], failed)
        for name in seen: step(name, lambda: None)
        return
visit([('opens on the sign-in page', opens), ('buttons and pages work', forms), ('typing works and a wrong address is refused', refuses), ('turning the phone keeps the page', rotates)])
def back():
    for _ in range(3):      # the first press may only close the keyboard
        adb('shell', 'input', 'keyevent', '4'); time.sleep(2)
        if not in_front(): break
    need(not in_front(), 'still in front'); start(); time.sleep(1); need(in_front(), 'did not come back')
step('back leaves the app, opening it again returns', back)
def offline():
    adb('shell', 'am', 'force-stop', PKG); adb('shell', 'svc', 'wifi', 'disable', check=False); adb('shell', 'svc', 'data', 'disable', check=False); time.sleep(2)
    opens(); adb('shell', 'svc', 'wifi', 'enable', check=False); adb('shell', 'svc', 'data', 'enable', check=False)
visit([('opens without a connection', offline)])
def drawn(): n = colours(); print('    ', n); need(n[0] > 20, f'the page looks empty: {n}')
step('the page is drawn', drawn)
def light():
    for night, back in [('yes', '0c0c0d'), ('no', 'f2f2f0')] * 3:
        adb('shell', 'cmd', 'uimode', 'night', night)
        for i in range(20):
            time.sleep(1); n = colours()
            if n[1][0][0] == back and n[0] > 20: break
            if i == 5:      # Android 10 waits until the screen has been off
                for key in ('223', '224', '82'): adb('shell', 'input', 'keyevent', key); time.sleep(1)
                start()
        need(n[1][0][0] == back and n[0] > 20, f'night mode {night} shows {n}'); need(in_front(), 'the app is gone')
step('follows light and dark', light)
step('no crash', lambda: need(PKG not in adb('logcat', '-d', '-s', 'AndroidRuntime:E', check=False), 'crashed'))
adb('shell', 'screencap', '-p', '/sdcard/o.png'); adb('pull', '/sdcard/o.png', 'android-screen.png')
print(f'{done}/{done} passed')
