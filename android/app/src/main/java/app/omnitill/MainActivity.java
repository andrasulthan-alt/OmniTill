package app.omnitill;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.ContentValues;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.res.Configuration;
import android.graphics.Color;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.print.PrintAttributes;
import android.print.PrintManager;
import android.provider.MediaStore;
import android.util.Log;
import android.view.View;
import android.view.ViewGroup;
import android.webkit.JavascriptInterface;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Toast;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.Collections;

/**
 * A window for the Rust app. The app (WebAssembly) is inside the APK and is served from a private https address,
 * so it opens without a connection. Only what a WebView cannot do by itself is here: printing, saving a file,
 * picking a photo, the back button. Sales go straight from the app to your own Supabase project.
 */
public final class MainActivity extends Activity {
    // Saved data belongs to this address. Changing it would make every installed till start empty.
    private static final String HOST = "appassets.androidplatform.net";
    private static final String START = "https://" + HOST + "/assets/www/index.html";
    private static final int PICK_PHOTO = 1;

    private WebView web;
    private ValueCallback<Uri[]> photo;

    @Override
    @SuppressLint("SetJavaScriptEnabled")
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        if (Build.VERSION.SDK_INT >= 33) setRecentsScreenshotEnabled(false); // no preview of sales in the list of recent apps
        web = new WebView(this);
        web.setBackgroundColor(Color.TRANSPARENT); // the window colour shows until the first page is drawn
        web.setDefaultFocusHighlightEnabled(false); // or Android 10 to 12 turn the whole page grey once a keyboard or scanner is used
        setContentView(web);

        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setAllowFileAccess(false);
        s.setAllowContentAccess(true); // to read the one photo that was picked; the page itself may not load content: addresses
        s.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        s.setSupportZoom(false);

        web.addJavascriptInterface(new Bridge(), "OmniTillAndroid");
        web.setWebViewClient(new Pages());
        web.setWebChromeClient(new Photos());
        if (state == null || web.restoreState(state) == null) web.loadUrl(START);
    }

    @Override
    protected void onSaveInstanceState(Bundle out) {
        super.onSaveInstanceState(out);
        web.saveState(out);
    }

    @Override
    protected void onDestroy() {
        ((ViewGroup) web.getParent()).removeView(web);
        web.destroy();
        super.onDestroy();
    }

    /** The app decides first: an open dialog closes. Then one page back, then out, with the till still running. */
    @Override
    public void onBackPressed() {
        web.evaluateJavascript("window.omnitillBack ? omnitillBack() : ''", answer -> {
            if ("\"done\"".equals(answer)) return;
            if ("\"\"".equals(answer) && web.canGoBack()) web.goBack();
            else moveTaskToBack(true);
        });
    }

    private final class Pages extends WebViewClient {
        @Override
        public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
            Uri u = request.getUrl();
            if (!HOST.equals(u.getHost())) return null;
            String path = u.getPath() == null ? "" : u.getPath();
            try {
                if (path.startsWith("/assets/")) {
                    String type = type(path);
                    InputStream file = getAssets().open(path.substring(8));
                    if ("text/html".equals(type) && oldEngine()) file = forOldEngine(file);
                    return new WebResourceResponse(type, type.startsWith("text/") ? "utf-8" : null, file);
                }
            } catch (IOException e) { /* no such file */ }
            return new WebResourceResponse("text/plain", "utf-8", 404, "Not found", Collections.emptyMap(), new ByteArrayInputStream(new byte[0]));
        }

        /** Engines before version 97 know only one word that lets a page run WebAssembly. */
        private boolean oldEngine() {
            PackageInfo engine = WebView.getCurrentWebViewPackage();
            String version = engine == null || engine.versionName == null ? "" : engine.versionName;
            try {
                return Integer.parseInt(version.split("\\.")[0]) < 97;
            } catch (NumberFormatException e) {
                return true;
            }
        }

        private InputStream forOldEngine(InputStream file) throws IOException {
            ByteArrayOutputStream all = new ByteArrayOutputStream();
            try (InputStream in = file) {
                byte[] part = new byte[8192];
                for (int n; (n = in.read(part)) > 0; ) all.write(part, 0, n);
            }
            String page = all.toString("UTF-8").replace("'wasm-unsafe-eval'", "'wasm-unsafe-eval' 'unsafe-eval'");
            return new ByteArrayInputStream(page.getBytes(StandardCharsets.UTF_8));
        }

        private String type(String path) {
            switch (path.substring(path.lastIndexOf('.') + 1)) {
                case "html": return "text/html";
                case "js": return "text/javascript";
                case "css": return "text/css";
                case "wasm": return "application/wasm";
                case "woff2": return "font/woff2";
                case "svg": return "image/svg+xml";
                case "png": return "image/png";
                case "webmanifest": return "application/manifest+json";
                default: return "application/octet-stream";
            }
        }

        @Override
        public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
            Uri u = request.getUrl();
            if (HOST.equals(u.getHost())) return false;
            if ("https".equals(u.getScheme()) || "mailto".equals(u.getScheme()) || "tel".equals(u.getScheme())) {
                try {
                    startActivity(new Intent(Intent.ACTION_VIEW, u));
                } catch (RuntimeException e) { /* no app for it */ }
            }
            return true; // the till never leaves its own page
        }

        /** Android may stop the page when memory runs out. Start it again instead of crashing. */
        @Override
        public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
            recreate();
            return true;
        }
    }

    private final class Photos extends WebChromeClient {
        @Override
        public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> callback, FileChooserParams params) {
            if (photo != null) photo.onReceiveValue(null);
            photo = callback;
            // Both show a picker and hand over only the chosen photo, so no storage permission is needed.
            Intent any = new Intent(Intent.ACTION_GET_CONTENT).addCategory(Intent.CATEGORY_OPENABLE).setType("image/*");
            Intent pick = Build.VERSION.SDK_INT >= 33 ? new Intent(MediaStore.ACTION_PICK_IMAGES).setType("image/*") : any;
            try {
                startActivityForResult(pick, PICK_PHOTO);
                return true;
            } catch (RuntimeException first) {
                try {
                    startActivityForResult(any, PICK_PHOTO);
                    return true;
                } catch (RuntimeException second) {
                    photo = null;
                    return false;
                }
            }
        }
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != PICK_PHOTO || photo == null) return;
        Uri u = result == RESULT_OK && data != null ? data.getData() : null;
        ValueCallback<Uri[]> give = photo;
        photo = null;
        Log.i("OmniTill", "photo picker answered " + result + (u == null ? " without a photo" : " with a photo"));
        if (u == null) {
            give.onReceiveValue(null);
            return;
        }
        // The page reads a private copy; see PickedPhoto. Copying a large photo takes a moment, so not on this thread.
        new Thread(() -> {
            Uri copy = PickedPhoto.copy(getApplicationContext(), u);
            runOnUiThread(() -> give.onReceiveValue(new Uri[] {copy != null ? copy : u}));
        }).start();
    }

    /** Called by the app as window.OmniTillAndroid. Runs on a WebView thread. */
    public final class Bridge {
        @JavascriptInterface
        public boolean saveFile(String name, String mime, String text) {
            // Only plain characters, and no dot at the start: that would hide the file or climb out of Downloads.
            String safe = name.replaceAll("[^A-Za-z0-9._-]", "_").replaceAll("^[._]+", "");
            if (safe.isEmpty()) safe = "omnitill-export";
            byte[] data = text.getBytes(StandardCharsets.UTF_8);
            String where = "Downloads";
            try {
                if (Build.VERSION.SDK_INT >= 29) {
                    ContentValues v = new ContentValues();
                    v.put(MediaStore.Downloads.DISPLAY_NAME, safe);
                    v.put(MediaStore.Downloads.MIME_TYPE, mime);
                    v.put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS);
                    Uri u = getContentResolver().insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, v);
                    if (u == null) return false;
                    try (OutputStream out = getContentResolver().openOutputStream(u)) {
                        if (out == null) return false;
                        out.write(data);
                    }
                } else {
                    // Android 8 and 9: the app's own folder needs no permission.
                    File dir = getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS);
                    if (dir == null) return false;
                    try (OutputStream out = new FileOutputStream(new File(dir, safe))) {
                        out.write(data);
                    }
                    where = "Android/data/" + getPackageName() + "/files/Download";
                }
            } catch (IOException | RuntimeException e) {
                return false;
            }
            String said = "Saved to " + where + ": " + safe;
            runOnUiThread(() -> Toast.makeText(MainActivity.this, said, Toast.LENGTH_LONG).show());
            return true;
        }

        @JavascriptInterface
        public void printPage() {
            runOnUiThread(() -> {
                PrintManager pm = getSystemService(PrintManager.class);
                String job = getString(R.string.app_name) + " receipt";
                if (pm != null) pm.print(job, web.createPrintDocumentAdapter(job), new PrintAttributes.Builder().build());
            });
        }

        /** Whether the phone itself is set to dark. */
        @JavascriptInterface
        public boolean night() {
            return (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
        }

        /** The bars at the top and bottom follow the look chosen in the app. */
        @JavascriptInterface
        @SuppressWarnings("deprecation")
        public void setLook(String look) {
            boolean light = "light".equals(look);
            runOnUiThread(() -> {
                int colour = light ? 0xFFF2F2F0 : 0xFF0C0C0D;
                getWindow().setStatusBarColor(colour);
                getWindow().setNavigationBarColor(colour);
                getWindow().getDecorView().setSystemUiVisibility(light ? View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR : 0);
            });
        }
    }
}
