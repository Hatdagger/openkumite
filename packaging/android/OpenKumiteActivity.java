package io.github.openkumite;

import android.app.NativeActivity;
import android.content.ActivityNotFoundException;
import android.content.ContentResolver;
import android.app.PendingIntent;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.provider.DocumentsContract;
import android.provider.DocumentsContract.Document;
import android.provider.OpenableColumns;
import android.view.View;
import android.widget.Toast;
import java.io.FileInputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.FilterInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.List;
import java.util.zip.ZipEntry;
import java.util.zip.ZipInputStream;

/**
 * The game's activity: Android's NativeActivity (the game is libopenkumite.so: lib.rs android_main) with what native
 * code cannot do. The system's pickers for the player's game files (a disc image's folder, the Half-Life folder, a
 * converted folder, or a .zip of any), copied on a thread of their own into the app's files folder as
 * assets.part (android.rs reads the progress below and converts the copy, or checks and keeps a converted one); and
 * the system bars hidden (immersive full screen).
 */
public class OpenKumiteActivity extends NativeActivity {
    /** NativeActivity waits for the native event loop to finish inside super.onDestroy(). */
    public volatile boolean destroying;

    /** The copy, read by android.rs: 0 none, 1 copying, 2 done, 3 failed (importError says why). */
    public volatile int importState;
    /** Bytes copied of all (a .zip: of the .zip read). */
    public volatile long importDone, importTotal;
    public volatile String importError;

    /** What pick() picks: a converted folder (manifest.json), a .zip, the folder of a disc image (its
     *  files: DISC_FILES), the Half-Life folder (its levels and textures: .bsp, .wad), a folder of games for Install
     *  all (every disc image's files in it and its sub-folders). */
    public static final int CONVERTED = 0, ZIP = 1, DISC = 2, GAME = 3, ALL = 4;
    /** A disc image's files, in every format the converters read (ok_converter_common's disc module). */
    private static final String[] DISC_FILES = {".cue", ".bin", ".iso", ".chd", ".ccd", ".img", ".mds", ".mdf", ".ecm", ".pbp", ".wav",
        ".zip", ".7z", ".tar", ".gz", ".tgz", ".xz", ".txz", ".zst", ".tzst"};
    private static final int PICK = 0x4F4B;

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        immersive();
    }

    @Override
    protected void onDestroy() {
        destroying = true;
        super.onDestroy();
    }

    @Override
    public void onWindowFocusChanged(boolean focus) {
        super.onWindowFocusChanged(focus);
        if (focus) immersive();
    }

    /** No status or navigation bar (a swipe from the edge shows them a moment). */
    @SuppressWarnings("deprecation")
    private void immersive() {
        getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
            | View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
            | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN);
    }

    private volatile int picking;

    /** From the game (any thread): the system's folder picker, or its file picker for a .zip (`what`: CONVERTED ...). */
    public void pick(final int what) {
        runOnUiThread(() -> {
            picking = what;
            Intent i = what == ZIP ? new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/zip")
                : new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
            try {
                startActivityForResult(i, PICK);
            } catch (ActivityNotFoundException e) {
                fail("This device has no file picker.");
            }
        });
    }

    /** From the game: the copy's outcome seen. */
    public void importSeen() {
        importState = 0;
    }

    @Override
    protected void onActivityResult(final int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != PICK || importState == 1) return;
        if (result != RESULT_OK || data == null || data.getData() == null) {
            // Release the pending selection so Back leaves the picker usable.
            importError = null;
            importState = 3;
            return;
        }
        final int what = picking;
        final Uri uri = data.getData();
        importDone = 0;
        importTotal = 0;
        importError = null;
        importState = 1;
        new Thread(() -> {
            File out = new File(getExternalFilesDir(null), "assets.part");
            try {
                delete(out);
                if (what == ZIP) unzip(uri, out); else copyTree(uri, out, what);
                importState = 2;
            } catch (Exception e) {
                delete(out);
                String m = e.getMessage();
                fail(m != null && (m.startsWith("That ") || m.startsWith("Not enough")) ? m : "The copy stopped: " + e + ". Try again.");
            }
        }, "import").start();
    }

    private static boolean isDiscFile(String lower) {
        for (String e : DISC_FILES) {
            if (lower.endsWith(e)) return true;
        }
        return false;
    }

    private void fail(String message) {
        importError = message;
        importState = 3;
    }

    /** The picked folder's files (hidden ones left out) copied into `out`: a converted game's below its shallowest
     *  manifest.json; a disc image's files (DISC_FILES) in the folder itself; the game's levels and textures. */
    private void copyTree(Uri tree, File out, int what) throws IOException {
        ContentResolver cr = getContentResolver();
        List<Object[]> all = new ArrayList<>();
        list(cr, tree, DocumentsContract.getTreeDocumentId(tree), "", all);
        String base = "";
        if (what == CONVERTED) {
            base = null;
            for (Object[] f : all) {
                String b = convertedBase((String) f[1]);
                if (b != null && (base == null || depth(b) < depth(base))) base = b;
            }
            if (base == null) throw new IOException("That folder has no manifest.json. Choose the converted game folder or open Game data to convert your disc image.");
        }
        List<Object[]> files = new ArrayList<>();
        long need = 0;
        for (Object[] f : all) {
            String p = ((String) f[1]).toLowerCase(java.util.Locale.ROOT);
            boolean wanted = what == DISC ? !p.contains("/") && isDiscFile(p)
                : what == ALL ? isDiscFile(p)
                : what == GAME ? p.endsWith(".bsp") || p.endsWith(".wad") : true;
            if (wanted && ((String) f[1]).startsWith(base)) {
                files.add(f);
                need += (Long) f[2];
            }
        }
        if (files.isEmpty()) {
            throw new IOException(what == ALL ? "That folder has no disc images in it or in its folders (.cue, .bin, .chd, .iso, .ccd, .mds, .ecm, .pbp, or a .zip or .7z of one). Choose the folder that holds your games."
                : what == DISC ? "That folder has no disc image in it (.cue, .bin, .chd, .iso, .ccd, .mds, .ecm, .pbp, or a .zip or .7z of it). Choose the folder that holds the disc image's files."
                : "That folder has no levels (.bsp). Choose the Half-Life folder, with cstrike/ and valve/.");
        }
        File dir = out.getParentFile();
        if (dir.getUsableSpace() < need) {
            throw new IOException(String.format("Not enough space: the game needs %.1f GB and this device has %.1f GB free. Free some space, then try again.", need / 1e9, dir.getUsableSpace() / 1e9));
        }
        importTotal = need;
        byte[] buf = new byte[1 << 20];
        for (Object[] f : files) {
            File to = new File(out, ((String) f[1]).substring(base.length()));
            to.getParentFile().mkdirs();
            try (InputStream in = cr.openInputStream(DocumentsContract.buildDocumentUriUsingTree(tree, (String) f[0]))) {
                if (in == null) throw new IOException("cannot read " + f[1]);
                copy(in, to, buf, true);
            }
        }
    }

    /** Where a converted game data folder starts, by one of its files: the folder of a manifest.json, or for a pack's
     *  (packs/<kind>/manifest.json, Soulcalibur II's packs/sc2/sc2.json) the folder that holds packs/, so a desktop's
     *  whole game data folder (its Tekken 3 pack and its packs/, or packs/ alone) comes over as it is. */
    private static String convertedBase(String p) {
        String[] parts = p.split("/");
        int n = parts.length;
        if (n >= 3 && parts[n - 3].equals("packs") && (parts[n - 1].equals("manifest.json") || parts[n - 1].equals("sc2.json"))) {
            StringBuilder b = new StringBuilder();
            for (int i = 0; i < n - 3; i++) b.append(parts[i]).append('/');
            return b.toString();
        }
        if (parts[n - 1].equals("manifest.json")) return p.substring(0, p.length() - "manifest.json".length());
        return null;
    }

    private static int depth(String path) {
        return path.length() - path.replace("/", "").length();
    }

    /** From the game (any thread): an update's APK given to the system's installer (update.rs). Android asks to allow
     *  installs from this app the first time, then whether to update; it installs only an APK signed by the same key. */
    public void installApk(final String path) {
        new Thread(() -> {
            try {
                PackageInstaller pi = getPackageManager().getPackageInstaller();
                PackageInstaller.SessionParams params = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
                params.setAppPackageName(getPackageName());
                int id = pi.createSession(params);
                try (PackageInstaller.Session session = pi.openSession(id)) {
                    File apk = new File(path);
                    try (InputStream in = new FileInputStream(apk); OutputStream out = session.openWrite("openkumite.apk", 0, apk.length())) {
                        byte[] buf = new byte[1 << 20];
                        for (int n; (n = in.read(buf)) > 0; ) out.write(buf, 0, n);
                        session.fsync(out);
                    }
                    Intent back = new Intent(this, OpenKumiteActivity.class).setAction(INSTALLED);
                    int flags = PendingIntent.FLAG_UPDATE_CURRENT | (android.os.Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0);
                    session.commit(PendingIntent.getActivity(this, 0, back, flags).getIntentSender());
                }
            } catch (Exception e) {
                toast("The update could not be installed: " + e.getMessage());
            }
        }, "update").start();
    }

    private static final String INSTALLED = "io.github.openkumite.INSTALLED";

    /** The installer's answer: its question to the player shown, or why it failed. */
    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        if (intent == null || !INSTALLED.equals(intent.getAction())) return;
        int status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
        if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
            Intent ask = intent.getParcelableExtra(Intent.EXTRA_INTENT);
            if (ask != null) {
                ask.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                startActivity(ask);
            }
        } else if (status != PackageInstaller.STATUS_SUCCESS) {
            String m = intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE);
            toast(status == PackageInstaller.STATUS_FAILURE_CONFLICT || status == PackageInstaller.STATUS_FAILURE_INCOMPATIBLE
                ? "This update is signed by another key than the installed game: uninstall it once, then install the update."
                : "The update was not installed" + (m != null ? ": " + m : "."));
        }
    }

    /** From the game: a web page in the browser. */
    public void openUrl(final String url) {
        runOnUiThread(() -> {
            try {
                startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)));
            } catch (ActivityNotFoundException e) {
                toast("No browser to open " + url);
            }
        });
    }

    private void toast(final String m) {
        runOnUiThread(() -> Toast.makeText(this, m, Toast.LENGTH_LONG).show());
    }

    /** The files under document `doc` of `tree` (document id, path, size). */
    private void list(ContentResolver cr, Uri tree, String doc, String path, List<Object[]> out) throws IOException {
        String[] columns = { Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE, Document.COLUMN_SIZE };
        try (Cursor c = cr.query(DocumentsContract.buildChildDocumentsUriUsingTree(tree, doc), columns, null, null, null)) {
            if (c == null) throw new IOException("That folder could not be read.");
            while (c.moveToNext()) {
                String name = c.getString(1);
                if (name == null || name.startsWith(".") || name.contains("/")) continue;
                if (Document.MIME_TYPE_DIR.equals(c.getString(2))) list(cr, tree, c.getString(0), path + name + "/", out);
                else out.add(new Object[] { c.getString(0), path + name, c.getLong(3) });
            }
        }
    }

    /** A .zip's files into `out` (its folder inside, if any, is found by android.rs). */
    private void unzip(Uri zip, File out) throws IOException {
        ContentResolver cr = getContentResolver();
        try (Cursor c = cr.query(zip, new String[] { OpenableColumns.SIZE }, null, null, null)) {
            if (c != null && c.moveToFirst()) importTotal = c.getLong(0);
        }
        InputStream raw = cr.openInputStream(zip);
        if (raw == null) throw new IOException("That file could not be read.");
        // (the progress: the .zip's bytes read)
        InputStream counted = new FilterInputStream(raw) {
            @Override
            public int read(byte[] b, int off, int len) throws IOException {
                int n = super.read(b, off, len);
                if (n > 0) importDone += n;
                return n;
            }
        };
        String root = out.getCanonicalPath() + File.separator;
        byte[] buf = new byte[1 << 20];
        try (ZipInputStream z = new ZipInputStream(counted)) {
            for (ZipEntry e; (e = z.getNextEntry()) != null; ) {
                File to = new File(out, e.getName());
                // (an entry may not climb out of the folder)
                if (!to.getCanonicalPath().startsWith(root)) throw new IOException("a file outside the folder: " + e.getName());
                if (e.isDirectory()) {
                    to.mkdirs();
                    continue;
                }
                to.getParentFile().mkdirs();
                copy(z, to, buf, false);
            }
        }
    }

    private void copy(InputStream in, File to, byte[] buf, boolean count) throws IOException {
        try (OutputStream o = new FileOutputStream(to)) {
            for (int n; (n = in.read(buf)) > 0; ) {
                o.write(buf, 0, n);
                if (count) importDone += n;
            }
        }
    }

    private static void delete(File f) {
        File[] kids = f.listFiles();
        if (kids != null) for (File k : kids) delete(k);
        f.delete();
    }
}
