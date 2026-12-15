# OmniTill for Android

The Android app is one Java class around the Rust app. The Rust app is bundled inside the APK and served from a private
https address, so the app opens instantly, works offline, and does not need Chrome. Sales still go straight to your own
Supabase project. The app has only the internet permission, no analytics and no ads, and Android backup is switched off.

## Get the APK

- **GitHub Releases:** download `OmniTill-x.y.z.apk` from the latest release.
- **Obtainium:** add this repository's URL. It follows new releases by itself.
- Check the file with `SHA256SUMS.txt` from the same release.

## Build it yourself in GitHub (one-time setup)

An APK must be signed with one key, and **the same key must be used for every update**, or Android will refuse to update the
app. You create that key once and keep it forever.

1. Create the key on your computer (needs Java):

   ```bash
   keytool -genkeypair -v -storetype PKCS12 -keystore omnitill-release.p12 \
     -alias omnitill -keyalg RSA -keysize 4096 -validity 36500 \
     -dname "CN=OmniTill, O=Your name"
   ```

2. Turn it into text so GitHub can store it:

   ```bash
   base64 -w0 omnitill-release.p12      # Linux
   base64 -i omnitill-release.p12       # macOS
   ```

3. In the repository open **Settings, Secrets and variables, Actions, New repository secret** and add four secrets:

   | Secret | Value |
   | --- | --- |
   | `KEYSTORE` | the long base64 text from step 2 |
   | `KEYSTORE_PASSWORD` | the password you typed in step 1 |
   | `SIGNING_KEY_ALIAS` | `omnitill` |
   | `SIGNING_KEY_PASSWORD` | the key password (the same as the store password for PKCS12) |

4. **Back up `omnitill-release.p12` and its password** somewhere safe and offline (a USB stick). Never commit it to the repository
   and never paste it in a chat. If you lose it, users must uninstall before they can install a build signed with a new key.

5. Publish a release: set the version in `Cargo.toml`, then create a release on GitHub with the matching tag, such as `v2.0.0`.
   The workflow builds, signs and attaches the APK.

Without the secrets the workflow still builds an APK, signed with a throwaway debug key. It installs fine for testing but
cannot be updated by a properly signed build.

## Build locally

```bash
cargo xtask build
cd android
./gradlew assembleRelease     # needs JDK 17 and the Android SDK
```

## What the Java class does

- Serves the bundled app from `https://appassets.androidplatform.net/`, a secure address, so the PIN lock's cryptography works.
- Opens any other link in your browser instead of inside the till.
- Blocks file access, cleartext traffic and mixed content.
- Hides the sales screen in the list of recent apps (Android 13 and later).
- Adds what a WebView lacks: saving a CSV file, printing a receipt, picking one photo without a storage permission.
- Asks the app first when the back button is pressed, so an open dialog closes instead of the page.

It uses no libraries. It runs on Android 10 and later, also with the Android System WebView the phone came with
(version 74 or newer). Android 8 and 9 need an updated one.
