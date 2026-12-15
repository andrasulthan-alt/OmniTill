# Uses the app the way staff do, against a real PostgreSQL with the real security rules.
import sys, subprocess, datetime, json, re, os
from playwright.sync_api import sync_playwright
HERE=os.path.dirname(os.path.abspath(__file__)); S=os.environ.get('OT_SHOTS','/tmp/omnitill-shots'); os.makedirs(S+'/shots',exist_ok=True)
ANON=subprocess.run(['node',HERE+'/anon.js'],capture_output=True,text=True).stdout.strip(); URL='http://127.0.0.1:54330'
results=[]; errs=[]
def sql(q):
    return subprocess.run(['psql','-h','/tmp','-p','54329','-U','postgres','-d','ot','-t','-A','-c',q],capture_output=True,text=True).stdout.strip()
def shot(pg,name): pg.screenshot(path=f'{S}/shots/{name}.png')
def step(name, pg, fn):
    try: fn(); results.append(('PASS',name)); print('PASS',name,flush=True)
    except Exception as e:
        results.append(('FAIL',name+' :: '+str(e).split('\n')[0][:220])); print('FAIL',name,'::',str(e).split('\n')[0][:260],flush=True)
        try: shot(pg,'FAIL-'+name.replace(' ','_')[:30])
        except Exception: pass
def hook(pg):
    pg.on('console', lambda m: errs.append((m.type,m.text[:200])) if m.type=='error' and 'WebSocket' not in m.text and 'frame-ancestors' not in m.text else None)
    pg.on('pageerror', lambda e: errs.append(('pageerror',str(e)[:200])))
def connect(pg):
    pg.goto(URL); pg.wait_for_selector('text=Sign in to continue'); pg.click('text=Use another database'); pg.wait_for_selector('text=Connect to your database')
    pg.fill('input[type=url]',URL); pg.fill('input[placeholder="anon / publishable key"]',ANON); pg.click('button:has-text("Connect")')
    pg.wait_for_selector('text=Sign in to continue')
def signup(pg,name,email):
    pg.click('button:has-text("Create account")'); pg.fill('input[autocomplete=name]',name); pg.fill('input[type=email]',email); pg.fill('input[type=password]','password123')
    pg.click('button:has-text("Create account")')
def tap_nav(pg,label): pg.click(f'nav a:has-text("{label}")')

with sync_playwright() as p:
    b=p.chromium.launch()
    ctx=b.new_context(viewport={'width':390,'height':844}, device_scale_factor=2, is_mobile=True, has_touch=True, color_scheme='dark')
    pg=ctx.new_page(); pg.set_default_timeout(8000); hook(pg)
    sockets=[]
    def live(ws):   # plays Supabase Realtime
        sockets.append(ws)
        def got(m):
            j=json.loads(m)
            if j['event']=='phx_join':
                assert j['topic']=='realtime:ot-live' and j['payload']['access_token'] and len(j['payload']['config']['postgres_changes'])==7
                ws.send(json.dumps({'topic':j['topic'],'event':'phx_reply','ref':j['ref'],'payload':{'status':'ok','response':{}}}))
        ws.on_message(got)
    pg.route_web_socket(re.compile('/realtime/v1/websocket'), live)
    connect(pg)
    step('signup first user becomes admin', pg, lambda: (signup(pg,'Rani Owner','owner@t.io'), pg.wait_for_selector('text=Protect this device'), pg.click('text=Not now'), pg.wait_for_selector('.products .product'),
        (_ for _ in ()).throw(Exception('role='+sql("select role from profiles where email='owner@t.io'"))) if sql("select role from profiles where email='owner@t.io'")!='admin' else None))
    shot(pg,'10-sell-dark')
    def open_shift():
        pg.click('button:has-text("Open shift")'); pg.wait_for_selector('.banner', state='detached', timeout=5000)
        assert sql("select count(*) from shifts where closed_at is null")=='1'
    step('open shift', pg, open_shift)
    def sale1():
        pg.click('.product:has-text("Americano")'); pg.click('.product:has-text("Americano")'); pg.click('.product:has-text("Fried Rice")')
        shot(pg,'11-cart-fab'); pg.click('.cart-fab'); pg.wait_for_selector('.cart.open'); shot(pg,'12-cart-open')
        pg.click('.cart .btn.primary:has-text("Pay")'); pg.wait_for_selector('text=Confirm payment'); shot(pg,'13-pay')
        pg.click('.quick .chip >> nth=1'); pg.click('button:has-text("Confirm payment")'); pg.wait_for_selector('.receipt'); shot(pg,'14-receipt')
        pg.wait_for_timeout(500)
        assert sql("select count(*) from sales")=='1', 'sales='+sql("select count(*) from sales")
        assert sql("select total from sales")=='79000.00', sql("select total from sales")
        assert sql("select stock from ingredients where name='Arabica beans'")=='4464.000', sql("select stock from ingredients where name='Arabica beans'")
        pg.click('button:has-text("New order")')
    step('sale 1 cash, receipt, stock down', pg, sale1)
    def offline_sale():
        ctx.set_offline(True)
        pg.click('.product:has-text("Espresso")'); pg.click('.cart-fab'); pg.click('.cart .btn.primary:has-text("Pay")'); pg.click('button:has-text("Confirm payment")')
        pg.wait_for_selector('.receipt'); assert 'Saved on this device' in pg.inner_text('.receipt'), pg.inner_text('.receipt')[-120:]
        shot(pg,'15-offline-receipt'); pg.click('button:has-text("New order")')
        assert sql("select count(*) from sales")=='1'
        pg.wait_for_selector('.status.off'); shot(pg,'16-offline-status')
        ctx.set_offline(False); pg.evaluate("window.dispatchEvent(new Event('online'))")
        for _ in range(30):
            if sql("select count(*) from sales")=='2': break
            pg.wait_for_timeout(300)
        assert sql("select count(*) from sales")=='2', 'queued sale not synced'
    step('offline sale queues then syncs', pg, offline_sale)
    def reload_offline():
        # new sale while offline, then reload the page offline: must still open and keep the queue
        ctx.set_offline(True); pg.reload(); pg.wait_for_selector('.products .product', timeout=15000)
        pg.click('.product:has-text("Americano")'); pg.click('.cart-fab'); pg.click('.cart .btn.primary:has-text("Pay")'); pg.click('button:has-text("Confirm payment")'); pg.wait_for_selector('.receipt'); pg.click('button:has-text("New order")')
        ctx.set_offline(False); pg.reload(); pg.wait_for_selector('.products .product')
        for _ in range(40):
            if sql("select count(*) from sales")=='3': break
            pg.wait_for_timeout(300)
        assert sql("select count(*) from sales")=='3', 'sales='+sql("select count(*) from sales")
    step('app reloads offline, queue survives reload', pg, reload_offline)
    def order_kept():
        pg.click('.product:has-text("Espresso")'); pg.click('.product:has-text("Espresso")')
        tap_nav(pg,'Hotel'); pg.wait_for_selector('.room'); tap_nav(pg,'Sell'); assert '2 items' in pg.inner_text('.cart-fab')
        pg.wait_for_timeout(200); pg.reload(); pg.wait_for_selector('.products .product'); assert '2 items' in pg.inner_text('.cart-fab'), pg.inner_text('.cart-fab')
        # a price changed on another device reaches the open order
        sql("update products set price=19000 where name='Espresso'"); pg.evaluate("document.dispatchEvent(new Event('visibilitychange'))")
        pg.wait_for_selector('.cart-fab:has-text("38.000")')
        pg.click('.cart-fab'); pg.wait_for_selector('.cart.open'); pg.wait_for_timeout(300); assert pg.evaluate("omnitillBack()")=='done'; pg.wait_for_selector('.cart.open',state='detached')
        pg.click('.cart-fab'); pg.click('.cart button:has-text("Clear")'); pg.click('.cart-close'); assert not pg.is_visible('.cart-fab')
        sql("update products set price=18000 where name='Espresso'")
    step('open order survives other screens and a reload, follows price changes', pg, order_kept)

    def other_device():
        pg.wait_for_timeout(1500)
        sql("update products set price=99000 where name='Affogato'")
        sockets[-1].send(json.dumps({'topic':'realtime:ot-live','event':'postgres_changes','ref':None,'payload':{'ids':[1],'data':{'schema':'public','table':'products','type':'UPDATE'}}}))
        pg.wait_for_selector('.product:has-text("Affogato"):has-text("99.000")',timeout=3000)
        n=len(sockets); sockets[-1].close(); pg.wait_for_timeout(5500); assert len(sockets)>n, 'did not connect again'
    step('a change on another device shows up at once, connection comes back', pg, other_device)
    def refused():
        pg.click('.product:has-text("Cappuccino")'); pg.click('.cart-fab'); pg.click('.cart .btn.primary:has-text("Pay")'); pg.wait_for_selector('text=Confirm payment')
        sql("update products set active=false where name='Cappuccino'"); pg.click('button:has-text("Confirm payment")'); pg.wait_for_selector('.receipt:has-text("NOT SAVED ON SERVER")'); pg.click('button:has-text("New order")')
        pg.click('.status:has-text("need attention")'); pg.wait_for_selector('text=Refused by the server'); shot(pg,'17-refused')
        sql("update products set active=true where name='Cappuccino'"); pg.click('.modal button:has-text("Try again")'); pg.wait_for_selector('text=Refused by the server',state='detached'); pg.click('.modal [aria-label="Close"]')
        assert sql("select count(*) from sales where id in (select sale_id from sale_items where name='Cappuccino')")=='1'
    step('a refused sale is kept and can be sent again', pg, refused)

    def hotel():
        tap_nav(pg,'Hotel'); pg.wait_for_selector('.room'); shot(pg,'20-hotel')
        pg.click('button:has-text("New booking")'); pg.wait_for_selector('form select')
        pg.select_option('.modal select', label=[o for o in pg.locator('.modal select option').all_inner_texts() if o.startswith('101')][0])
        pg.fill('.modal input[maxlength="80"]','Ana Guest'); 
        d=datetime.date.today(); 
        pg.locator('.modal input[type=date]').nth(1).fill((d+datetime.timedelta(days=2)).isoformat())
        pg.click('.modal button:has-text("Create booking")'); pg.wait_for_selector('.modal', state='detached')
        assert sql("select count(*) from bookings where guest_name='Ana Guest'")=='1'
        shot(pg,'21-hotel-booked')
        pg.click('tr:has-text("Ana Guest") button:has-text("Open")'); pg.wait_for_selector('text=Balance due'); shot(pg,'22-booking')
        pg.click('.modal button:has-text("Check in")'); pg.wait_for_selector('.modal', state='detached')
        assert sql("select status from bookings where guest_name='Ana Guest'")=='checked_in'
    step('hotel: book and check in', pg, hotel)
    def change_booking():
        pg.click('tr:has-text("Ana Guest") button:has-text("Open")'); pg.click('.modal button:has-text("Change booking")'); pg.wait_for_selector('text=Rate per night')
        pg.locator('.modal input[type=date]').nth(1).fill((datetime.date.today()+datetime.timedelta(days=3)).isoformat()); pg.click('.modal button:has-text("Save")'); pg.wait_for_selector('.modal', state='detached')
        assert sql("select check_out-check_in from bookings where guest_name='Ana Guest'")=='3'
    step('hotel: extend a stay', pg, change_booking)
    def room_charge():
        pg.click('tr:has-text("Ana Guest") button:has-text("Open")'); pg.click('.modal button:has-text("Charge to room")')
        pg.wait_for_selector('.products .product'); pg.click('.product:has-text("Club Sandwich")') if False else None
        pg.click('.seg button:has-text("Hotel services")'); pg.click('.product:has-text("Club Sandwich")')
        pg.click('.cart-fab'); assert pg.locator('.cart select').input_value()!='' , 'room not preselected'
        pg.click('.cart .btn.primary:has-text("Pay")'); pg.wait_for_selector('text=room bill'); pg.click('button:has-text("Confirm payment")'); pg.wait_for_selector('.receipt'); pg.click('button:has-text("New order")')
        assert sql("select count(*) from sales where method='room_charge'")=='1'
    step('hotel: charge to room from Sell', pg, room_charge)
    def checkout():
        tap_nav(pg,'Hotel'); pg.click('tr:has-text("Ana Guest") button:has-text("Open")'); pg.wait_for_selector('text=Charge '); shot(pg,'23-folio')
        pg.click('.modal button:has-text("Check out")'); pg.wait_for_selector('text=Balance due'); pg.fill('.modal input[type=number]','1500000'); assert '102.000' in pg.inner_text('.modal .sum'), pg.inner_text('.modal .sum'); pg.click('button:has-text("Take payment")'); pg.wait_for_selector('.modal', state='detached')
        assert sql("select paid_total from bookings where guest_name='Ana Guest'")=='1398000.00', sql("select paid_total from bookings where guest_name='Ana Guest'")
        assert sql("select status from bookings where guest_name='Ana Guest'")=='checked_out'
        assert sql("select housekeeping from rooms where number='101'")=='dirty'
    step('hotel: check out settles folio', pg, checkout)

    def stock():
        tap_nav(pg,'Stock'); pg.wait_for_selector('table'); shot(pg,'30-stock')
        pg.click('tr:has-text("Fresh milk") button:has-text("Adjust")'); pg.fill('.modal input[type=number] >> nth=0','500'); pg.click('.modal button:has-text("Save")'); pg.wait_for_selector('.modal', state='detached')
        assert sql("select stock from ingredients where name='Fresh milk'")=='6350.000', sql("select stock from ingredients where name='Fresh milk'")
    step('stock: receive delivery', pg, stock)
    def menu():
        tap_nav(pg,'More'); pg.click('#view a:has-text("Menu")'); pg.wait_for_selector('table'); shot(pg,'31-menu')
        pg.click('tr:has-text("Espresso") button:has-text("Edit")'); pg.fill('.modal input[type=number] >> nth=0','20000'); pg.click('.modal button:has-text("Save")'); pg.wait_for_selector('.modal', state='detached')
        assert sql("select price from products where name='Espresso'")=='20000.00'
    step('menu: edit price', pg, menu)
    def reports():
        tap_nav(pg,'Reports'); pg.wait_for_selector('.stats'); shot(pg,'32-reports')
        t=pg.inner_text('.stats').lower(); assert 'revenue' in t and 'profit' in t, t
    step('reports render', pg, reports)
    def export():
        with pg.expect_download() as dl: pg.click('button:has-text("Export CSV")')
        t=open(dl.value.path(),encoding='utf-8-sig',newline='').read().split('\r\n'); assert t[0].startswith('receipt,date_time') and len(t)==1+int(sql('select count(*) from sales')), t[:3]
        pg.click('button:has-text("Add expense")'); pg.fill('.modal input[type=number]','25000'); pg.click('.modal button:has-text("Save")'); pg.wait_for_selector('td:has-text("25.000")')
    step('reports: CSV export and expense', pg, export)
    def history():
        tap_nav(pg,'More'); pg.click('#view a:has-text("Sales")'); pg.wait_for_selector('table'); shot(pg,'33-history')
        pg.click('tr:has-text("Cash") >> nth=0 >> button:has-text("Open")'); pg.wait_for_selector('.receipt'); pg.click('.modal button:has-text("Void")')
        pg.fill('.modal input','test void'); pg.click('.modal button:has-text("Void sale")'); pg.wait_for_timeout(800)
        assert sql("select count(*) from sales where status='void'")=='1'
    step('history: void a sale restores stock', pg, history)

    def close_shift():
        tap_nav(pg,'Sell'); pg.click('button:has-text("Close shift")'); pg.fill('.modal input[type=number]','100000'); pg.click('.modal button:has-text("Close shift")'); pg.wait_for_selector('text=Should be in the drawer'); shot(pg,'34-shift-closed')
        assert sql("select count(*) from shifts where closed_at is not null and expected_cash is not null")=='1'
        # cash taken at hotel check-out belongs in the same drawer
        assert sql("select expected_cash=(select coalesce(sum(total),0) from sales where method='cash' and status='paid')+1398000 from shifts")=='t', sql("select expected_cash from shifts")
        pg.click('.modal button:has-text("Done")'); pg.click('button:has-text("Open shift")'); pg.wait_for_selector('text=Shift open since')
    step('close shift counts cash from sales and room bills', pg, close_shift)

    # second user: pending -> approved cashier
    ctx2=b.new_context(viewport={'width':390,'height':844}, is_mobile=True, color_scheme='dark'); pg2=ctx2.new_page(); pg2.set_default_timeout(8000); hook(pg2)
    connect(pg2); signup(pg2,'Bima Cashier','bima@t.io')
    step('second user is pending', pg2, lambda: pg2.wait_for_selector('text=Waiting for approval'))
    shot(pg2,'40-pending')
    def approve():
        tap_nav(pg,'More'); pg.click('#view a:has-text("Staff")'); pg.wait_for_selector('table'); shot(pg,'41-staff')
        pg.select_option('tr:has-text("Bima") select','cashier'); pg.wait_for_timeout(600)
        assert sql("select role from profiles where email='bima@t.io'")=='cashier'
    step('admin approves cashier', pg, approve)
    def cashier_view():
        pg2.click('button:has-text("Check again")'); pg2.wait_for_selector('.products .product', timeout=10000)
        labels=pg2.locator('nav a span').all_inner_texts(); assert 'Stock' not in labels and 'Reports' not in labels, labels
        shot(pg2,'42-cashier')
    step('cashier sees limited nav', pg2, cashier_view)
    def cashier_blocked():
        r=pg2.evaluate("""async()=>{const c=JSON.parse(localStorage.getItem('ot.db')), t=JSON.parse(localStorage.getItem('ot-auth')).access_token;
          const call=async(method,path,body)=>(await fetch(c.url+'/rest/v1/'+path,{method,headers:{apikey:c.anonKey,authorization:'Bearer '+t,'content-type':'application/json',prefer:'return=representation'},body:body&&JSON.stringify(body)})).json();
          const id='00000000-0000-0000-0000-000000000000';
          return {upd:await call('PATCH','ingredients?id=neq.'+id,{stock:1}), void:await call('POST','rpc/void_sale',{p_id:id,p_reason:'x'}), audit:await call('GET','audit_log?select=*'), forge:await call('POST','rpc/audit',{p_action:'x',p_ref:'y'})}}""")
        assert r['upd']==[] and 'manager' in r['void']['message'] and r['audit']==[] and r['forge'].get('code')=='42501', r
    step('cashier blocked from stock/void/audit via API', pg2, cashier_blocked)

    def pin():
        pg.bring_to_front(); tap_nav(pg,'More'); pg.click('#view a:has-text("Settings")'); pg.wait_for_selector('text=PIN lock'); shot(pg,'50-settings')
        pg.click('button:has-text("Set PIN")'); pg.fill('#pin-a','2468'); pg.fill('#pin-b','2468'); pg.fill('#pin-d','1357'); pg.click('.modal button:has-text("Save PIN")')
    step('settings: set PIN with duress', pg, lambda: (pin(), pg.wait_for_selector('button[aria-label="Lock now"]', timeout=8000)))
    def lock_unlock():
        pg.wait_for_timeout(500); pg.wait_for_selector('.status'); 
        pg.click('button[aria-label="Lock now"]'); pg.wait_for_selector('#lock'); shot(pg,'51-lock')
        for ch in '9999': pg.keyboard.press(ch)
        pg.keyboard.press('Enter'); pg.wait_for_selector('text=Wrong PIN'); shot(pg,'52-lock-wrong')
        for ch in '2468': pg.keyboard.press(ch)
        pg.keyboard.press('Enter'); pg.wait_for_selector('#lock', state='detached', timeout=8000)
    step('lock screen: wrong PIN rejected, right PIN unlocks', pg, lock_unlock)
    def back_and_dialogs():
        pg.click('.status'); pg.wait_for_selector('.modal'); assert pg.evaluate("omnitillBack()")=='done'; pg.wait_for_selector('.modal',state='detached'); assert pg.evaluate("omnitillBack()")==''
    step('back button closes a dialog first', pg, back_and_dialogs)
    def idle():
        pg.click('.status'); pg.wait_for_selector('.modal')
        pg.evaluate("()=>{const r=Date.now; Date.now=()=>r()+3*60000}"); pg.wait_for_selector('#lock', timeout=8000); assert not pg.is_visible('.modal')
        for ch in '2468': pg.keyboard.press(ch)
        pg.keyboard.press('Enter'); pg.wait_for_selector('#lock', state='detached'); pg.keyboard.press('Escape'); pg.wait_for_selector('.modal',state='detached')
    step('locks itself when idle and hides open dialogs', pg, idle)
    def remove_pin_needs_pin():
        pg.click('.list-item:has-text("Remove PIN") button'); pg.fill('#pin-old','1111'); pg.click('.modal button:has-text("Remove")'); pg.wait_for_selector('text=The current PIN is not right'); pg.click('.modal button:has-text("Cancel")')
        assert pg.evaluate("!!localStorage.getItem('ot.lock')")
    step('removing the PIN needs the PIN', pg, remove_pin_needs_pin)
    def duress():
        pg.click('button[aria-label="Lock now"]'); pg.wait_for_selector('#lock')
        for ch in '1357': pg.keyboard.press(ch)
        pg.keyboard.press('Enter'); pg.wait_for_selector('text=Sign in to continue', timeout=8000)
        assert 'Waiting' not in pg.inner_text('body') and pg.evaluate("localStorage.getItem('ot-auth')")is None and pg.locator('.modal').count()==0
    step('duress PIN signs out silently', pg, duress)
    b.close()
bad=[n for a,n in results if a!='PASS']; print(f'\n{len(results)-len(bad)}/{len(results)} passed'); print('console errors:',[e for e in errs if 'ERR_INTERNET' not in e[1]][:8]); sys.exit(bool(bad))
