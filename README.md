# OmniTill

A till for cafes and small hotels. It runs in the browser and on Android, keeps selling when the internet is down,
and stores everything in a Supabase project that belongs to you.

**[Open the web app](https://andrasulthan-alt.github.io/OmniTill/)** · **[Download the Android app](https://github.com/andrasulthan-alt/OmniTill/releases/latest)** · [Komi Store](https://github-store.org/app?repo=andrasulthan-alt/OmniTill)

> **New in 2.0:** the app is now written in Rust. You can close a shift and see whether the cash adds up, extend a guest's stay,
> and an open order is still there after you switch screens or restart. [What changed](#what-changed-in-20)

<p>
  <img src="docs/screenshots/01-sell.png" width="19%" alt="Menu on a phone">
  <img src="docs/screenshots/02-order.png" width="19%" alt="An open order">
  <img src="docs/screenshots/03-payment.png" width="19%" alt="Taking payment">
  <img src="docs/screenshots/04-receipt.png" width="19%" alt="Receipt">
  <img src="docs/screenshots/05-hotel.png" width="19%" alt="Hotel rooms">
</p>
<p>
  <img src="docs/screenshots/06-room-bill.png" width="19%" alt="A guest's bill">
  <img src="docs/screenshots/07-stock.png" width="19%" alt="Ingredient stock">
  <img src="docs/screenshots/08-reports.png" width="19%" alt="Reports">
  <img src="docs/screenshots/09-shift.png" width="19%" alt="A closed shift">
  <img src="docs/screenshots/10-lock.png" width="19%" alt="PIN lock">
</p>

<details><summary>On a computer</summary>

![Selling on a computer](docs/screenshots/11-desktop-sell.png)
![Reports in the light look](docs/screenshots/12-desktop-reports.png)

</details>

## What it does

**Cafe.** Menu with photos, discounts, tax and service charge. Cash, QRIS, card and transfer. Receipts to print.
Each cashier opens a shift with the cash in the drawer and counts it again at the end.

**Hotel.** Rooms, reservations, check-in and check-out. Food and services go on the room bill. The database refuses to book a
room twice for the same night.

**Stock.** Give a menu item a recipe and every sale takes the ingredients out of stock. A paid sale is never refused because
stock ran out; the number goes negative and you see it.

**Reports.** Revenue, cost of goods, expenses, profit, best sellers, payment methods, and a CSV file of every sale.

**Offline.** A sale is written to the device first and sent when there is a connection. Each sale gets its id on the device, so
sending it twice cannot charge twice. The menu, rooms and current bookings stay readable.

**Several devices.** A price changed on one till appears on the others within a second or so.

## Who can do what

| Role | |
| --- | --- |
| Pending | Nothing yet. Every new account starts here, except the first one, which becomes the admin. |
| Cashier | Sell, run their own shift, handle bookings, see their own sales. |
| Manager | Also the menu, stock, reports, expenses, changing bookings, voiding sales. |
| Admin | Also staff roles, business settings and the audit log. |

These rules are enforced by the database, not only by the screens.

## Set up your own

The published app opens on the author's database. To use your own, make a free [Supabase](https://supabase.com) project, then:

1. In **SQL Editor**, paste all of [`supabase/schema.sql`](supabase/schema.sql) and run it.
2. If you want a sample menu and rooms, run [`supabase/seed.sql`](supabase/seed.sql) too.
3. In **Authentication, Sign In / Providers, Email**, turn off *Confirm email*, or each new staff member has to confirm by email first.
4. In **Project settings, API**, copy the Project URL and the anon (public) key. Never use the `service_role` key here.
5. In OmniTill, tap **Use another database** on the sign-in page, paste both, and create your account. You are the admin.

To give your staff an app that is already connected, put the two values in [`crates/app/src/config.rs`](crates/app/src/config.rs)
and build your own copy. Both are public by design; the security rules in the database protect the data.

A free Supabase project goes to sleep after a week without use. Open its dashboard to wake it.

**Coming from 1.x?** Run [`supabase/migrations/003_shift_cash_and_function_rights.sql`](supabase/migrations/003_shift_cash_and_function_rights.sql)
once. It closes a security gap (see below) and counts cash from room bills when a shift is closed. The app works without it,
but run it soon. Installed apps update in place and keep the sign-in, the PIN and sales that were not sent yet.

## The PIN

A PIN locks the till when nobody touches it. Only a salted PBKDF2 hash is stored, on the device. Wrong tries make you wait longer
each time, and after twelve the device signs out and clears its copies. You can set a second, duress PIN that does the same at
once without saying so. Sales that were not sent yet always stay. Changing or removing the PIN asks for the current one.

The PIN guards a device that is left alone. Your account is guarded by its password.

## What changed in 2.0

- All screens, the Supabase client, the offline queue and the live updates are Rust, compiled to WebAssembly. supabase-js is gone.
  What is left of JavaScript starts the app and keeps it available offline, because browsers only accept JavaScript there.
- Money is calculated with exact decimals. 20,000 random orders gave the same totals as PostgreSQL.
- New: closing a shift, changing a booking, editing a room, ingredients can be brought back after hiding.
- Fixed: an open order vanished when you opened another screen. A CSV export stopped at 1,000 sales. Saving a menu item on a bad
  connection could empty its recipe. The lock could come late after the phone slept. Open dialogs stayed on screen after signing
  out. Reopening the app offline after an hour asked for the password.
- Security: any signed-in account could write false lines in the audit log through the API. Migration 003 stops that.
- The Android app has no libraries in it any more, follows the light or dark look, and its back button closes a dialog first.
- 2.0.1 runs on Android 10 and newer even when the phone never got a newer Android System WebView.
- 2.0.2 fixes adding a photo on Android 13 and 14 phones with an older WebView, and shows who did what in the audit log.

## Build it

You need Rust 1.97 with the `wasm32-unknown-unknown` target. [`wasm-opt`](https://github.com/WebAssembly/binaryen/releases) is optional and makes the result smaller.

```bash
cargo xtask build      # the website, in dist/
cargo test             # the rules of the till
bash test/run.sh       # database and browser tests, see the top of the file for what they need
```

| Folder | |
| --- | --- |
| `crates/core` | Money, orders, offline queue, PIN rules. No browser code, so it is easy to test. |
| `crates/app` | The screens, in [Leptos](https://leptos.dev). |
| `crates/xtask` | Builds the website. |
| `web` | Page, styles, fonts, icons, service worker. |
| `android` | The Android app around the website. [Signing and building](android/README.md). |
| `supabase` | Tables, security rules and functions. |
| `test` | Browser and database tests, with a small stand-in for Supabase. |

Every push to `main` is tested, published to GitHub Pages and built into an APK that is tried out on emulators with Android 10 to 17, including saving a CSV file, printing and picking a photo. A tag such as `v2.0.0` makes a release.

## Licence

[MIT](LICENSE). OmniTill grew out of SENJA POS. The fonts Doto, Space Mono and Inter are under the SIL Open Font Licence 1.1.
The look is inspired by Nothing OS; this project has no connection with Nothing Technology Limited.
