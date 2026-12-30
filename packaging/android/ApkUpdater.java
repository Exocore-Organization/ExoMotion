package com.exomotion;

import android.Manifest;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageInstaller;
import android.content.pm.PackageManager;
import android.content.pm.Signature;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import org.json.JSONArray;
import org.json.JSONObject;
import java.io.*;
import java.net.URL;
import java.security.MessageDigest;
import java.util.HashSet;
import java.util.Set;
import java.util.zip.ZipFile;
import javax.net.ssl.HttpsURLConnection;

/** Direct-install updates. No browser, no external storage, and no silent install. */
final class ApkUpdater {
    static final int UNKNOWN_SOURCES = 83;
    static final String RESULT = "com.exomotion.UPDATE_RESULT";
    static final String PREFS = "exomotion_update";
    private static final String REPO = "Exocore-Organization/ExoMotion";
    private static final long MAX_APK = 256L * 1024 * 1024;
    private static final int NOTICE = 9471;
    private static volatile ApkUpdater active;
    private final EditorActivity activity;
    private volatile String state = "idle", message = "";
    private volatile long downloaded, total;
    private volatile boolean cancelled;
    private volatile File candidate;
    private volatile Intent pendingConfirmation;
    private String expectedTag, expectedAbi;

    ApkUpdater(EditorActivity activity) { this.activity = activity; }
    void cleanupStaleDownload() {
        if (activity.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getInt("session", -1) < 0)
            cache(activity).delete();
    }
    private static File cache(Context c) { return new File(c.getCacheDir(), "exomotion-update.apk"); }
    private void set(String phase, String text) { message = text; state = phase; }
    String status() {
        try {
            return new JSONObject().put("state", state).put("message", message)
                    .put("downloaded", downloaded).put("total", total).toString();
        } catch (Exception e) { return "{\"state\":\"error\",\"message\":\"Update status unavailable\"}"; }
    }
    synchronized void start(String tag, String abi) {
        if ("downloading".equals(state) || "verifying".equals(state) ||
                "installing".equals(state) || "confirmation".equals(state) || "permission".equals(state) || "ready".equals(state)) return;
        int previous = activity.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getInt("session", -1);
        if (previous >= 0 && activity.getPackageManager().getPackageInstaller().getSessionInfo(previous) != null) {
            set("error", "An Android installation is already pending. Complete or cancel it first."); return;
        }
        if (previous >= 0) clearPending(activity);
        if (!tag.matches("v[0-9]+[.][0-9]+[.][0-9]+") || !abi.matches("armeabi-v7a|arm64-v8a|x86|x86_64")) {
            set("error", "Unsupported update version or architecture."); return;
        }
        active = this;
        cancelled = false; downloaded = total = 0; candidate = null;
        expectedTag = tag; expectedAbi = abi;
        set("downloading", "Finding your official APK…");
        new Thread(() -> {
            try {
                download(tag, abi);
                if (cancelled) throw new InterruptedIOException("Cancelled");
                set("ready", "Verified. Ready for Android installation.");
                activity.runOnUiThread(() -> { if (activity.updateUiResumed()) requestInstall(); });
            } catch (Exception e) {
                cache(activity).delete(); candidate = null;
                set(cancelled ? "cancelled" : "error", cancelled ? "Update cancelled." :
                        (e instanceof IOException ? e.getMessage() : "APK could not be verified or downloaded."));
            }
        }, "ExoMotion update download").start();
    }
    synchronized void cancel() {
        if ("installing".equals(state) || "confirmation".equals(state)) return;
        cancelled = true;
        // The download thread owns its file until it stops.
        if (!"downloading".equals(state) && !"verifying".equals(state)) {
            cache(activity).delete(); candidate = null; set("cancelled", "Update cancelled.");
        }
    }
    void resumed() {
        if ("permission".equals(state) && activity.getPackageManager().canRequestPackageInstalls()) {
            requestInstall();
        }
    }

    private static String hex(byte[] hash) {
        StringBuilder b = new StringBuilder();
        for (byte x : hash) b.append(String.format(java.util.Locale.ROOT, "%02x", x & 255));
        return b.toString();
    }
    static boolean allowedDownloadHost(URL url, boolean asset) {
        String host = url.getHost();
        return "https".equals(url.getProtocol()) && (url.getPort() == -1 || url.getPort() == 443)
                && url.getUserInfo() == null && (asset
                ? ("github.com".equals(host) || "release-assets.githubusercontent.com".equals(host)
                || "objects.githubusercontent.com".equals(host))
                : "api.github.com".equals(host));
    }
    private static HttpsURLConnection open(URL url, boolean asset) throws IOException {
        for (int i = 0; i < 6; i++) {
            if (!allowedDownloadHost(url, asset)) throw new IOException("Unexpected update download destination.");
            HttpsURLConnection c = (HttpsURLConnection) url.openConnection();
            c.setConnectTimeout(15000); c.setReadTimeout(20000); c.setInstanceFollowRedirects(false);
            c.setUseCaches(false); c.setRequestProperty("User-Agent", "ExoMotion-Android");
            c.setRequestProperty("Accept", asset ? "application/octet-stream" : "application/vnd.github+json");
            int code = c.getResponseCode();
            if (code == 200) return c;
            String next = c.getHeaderField("Location"); c.disconnect();
            if (!asset || code < 300 || code >= 400 || next == null) throw new IOException("Update server returned HTTP " + code);
            url = new URL(url, next);
        }
        throw new IOException("Too many update redirects.");
    }
    private static JSONObject metadata(String tag) throws Exception {
        HttpsURLConnection c = open(new URL("https://api.github.com/repos/" + REPO + "/releases/tags/" + tag), false);
        try (InputStream in = c.getInputStream()) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buf = new byte[8192];
            for (int n; (n = in.read(buf)) != -1;) {
                if (out.size() + n > 512 * 1024) throw new IOException("Release metadata too large.");
                out.write(buf, 0, n);
            }
            return new JSONObject(out.toString("UTF-8"));
        } finally { c.disconnect(); }
    }
    static String assetName(String abi, String pkg) throws IOException {
        String label;
        switch (abi) {
            case "armeabi-v7a": label = "32bit"; break;
            case "arm64-v8a": label = "64bit"; break;
            case "x86": case "x86_64": label = abi; break;
            default: throw new IOException("Unsupported Android architecture.");
        }
        String variant;
        if ("com.exomotion".equals(pkg)) variant = "release";
        else if ("com.exomotion.debug".equals(pkg)) variant = "debug";
        else throw new IOException("Unsupported installed package.");
        return "ExoMotion-" + label + "-" + variant + ".apk";
    }
    private void download(String tag, String abi) throws Exception {
        String pkg = activity.getPackageName(), name = assetName(abi, pkg);
        JSONObject release = metadata(tag);
        if (release.optBoolean("draft") || release.optBoolean("prerelease") || !tag.equals(release.optString("tag_name")))
            throw new IOException("Update is not an official stable release.");
        JSONArray assets = release.getJSONArray("assets");
        JSONObject apk = null;
        for (int i = 0; i < assets.length(); ++i) {
            JSONObject a = assets.getJSONObject(i);
            if (name.equals(a.optString("name"))) { if (apk != null) throw new IOException("Duplicate APK asset."); apk = a; }
        }
        if (apk == null) throw new IOException("No matching " + name + " in this release.");
        String url = "https://github.com/" + REPO + "/releases/download/" + tag + "/" + name;
        String digest = apk.optString("digest");
        long size = apk.optLong("size");
        if (!url.equals(apk.optString("browser_download_url")) || !"uploaded".equals(apk.optString("state"))
                || !digest.matches("sha256:[0-9a-f]{64}") || size <= 0 || size > MAX_APK)
            throw new IOException("Release APK has no valid published checksum.");
        total = size;
        File file = cache(activity);
        if (file.exists() && !file.delete()) throw new IOException("Could not clear the prior update.");
        if (activity.getCacheDir().getUsableSpace() < 2 * size + 32L * 1024 * 1024)
            throw new IOException("Not enough space to download and stage the update.");
        MessageDigest hash = MessageDigest.getInstance("SHA-256");
        HttpsURLConnection c = open(new URL(url), true);
        set("downloading", "Downloading " + name);
        try (InputStream in = c.getInputStream(); FileOutputStream out = new FileOutputStream(file)) {
            byte[] buf = new byte[64 * 1024];
            long count = 0;
            for (int n; (n = in.read(buf)) != -1;) {
                if (cancelled) throw new InterruptedIOException("Cancelled");
                count += n;
                if (count > size) throw new IOException("APK exceeded the published size.");
                hash.update(buf, 0, n); out.write(buf, 0, n); downloaded = count;
            }
            out.getFD().sync();
        } finally { c.disconnect(); }
        set("verifying", "Checking APK integrity and signing identity…");
        if (file.length() != size || !digest.substring(7).equals(hex(hash.digest())))
            throw new IOException("APK checksum mismatch. Update discarded.");
        verify(file, tag, abi);
        candidate = file;
    }
    private static Set<String> signerHashes(PackageInfo info) throws Exception {
        if (info == null || info.signingInfo == null) throw new IOException("Missing APK signing information.");
        Set<String> result = new HashSet<>();
        for (Signature cert : info.signingInfo.getApkContentsSigners())
            result.add(hex(MessageDigest.getInstance("SHA-256").digest(cert.toByteArray())));
        if (result.isEmpty()) throw new IOException("APK is not signed.");
        return result;
    }
    private void verify(File file, String tag, String abi) throws Exception {
        PackageManager pm = activity.getPackageManager();
        PackageInfo old = pm.getPackageInfo(activity.getPackageName(), PackageManager.GET_SIGNING_CERTIFICATES);
        PackageInfo next = pm.getPackageArchiveInfo(file.getAbsolutePath(), PackageManager.GET_SIGNING_CERTIFICATES);
        String version = tag.substring(1) + (activity.getPackageName().endsWith(".debug") ? "-debug" : "");
        if (next == null || !old.packageName.equals(next.packageName) || !version.equals(next.versionName)
                || next.getLongVersionCode() <= old.getLongVersionCode() || !signerHashes(old).equals(signerHashes(next)))
            throw new IOException("APK package, version or signing identity does not match the installed app.");
        // An already-installed 32-bit variant remains 32-bit even on a 64-bit phone.
        try (ZipFile zip = new ZipFile(file)) {
            String target = "lib/" + abi + "/libexomotion_app.so";
            if (zip.getEntry(target) == null) throw new IOException("APK architecture does not match the installed app.");
            java.util.Enumeration<? extends java.util.zip.ZipEntry> entries = zip.entries();
            while (entries.hasMoreElements()) {
                String n = entries.nextElement().getName();
                if (n.startsWith("lib/") && n.endsWith("/libexomotion_app.so") && !n.equals(target))
                    throw new IOException("Unexpected APK architecture.");
            }
        }
    }
    void requestInstall() {
        activity.runOnUiThread(() -> {
            if ("confirmation".equals(state)) {
                Intent confirm = pendingConfirmation;
                if (confirm != null && activity.updateUiResumed()) {
                    try { activity.startActivity(confirm); } catch (RuntimeException ignored) {}
                }
                return;
            }
            if (!"ready".equals(state) && !"permission".equals(state)) return;
            if (!activity.updateUiResumed() || candidate == null || !candidate.isFile()) return;
            if (!activity.getPackageManager().canRequestPackageInstalls()) {
                set("permission", "Allow installs from ExoMotion, then return to continue.");
                try { activity.startActivityForResult(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        Uri.parse("package:" + activity.getPackageName())), UNKNOWN_SOURCES); }
                catch (RuntimeException e) { set("error", "Open Android settings to allow this app to install updates."); }
                return;
            }
            // The native app's normal pause checkpoint is also run when the Android installer opens.
            set("installing", "Preparing Android’s installer. Confirm the update when asked.");
            new Thread(this::stageInstall, "ExoMotion APK installer").start();
        });
    }
    private void stageInstall() {
        PackageInstaller installer = activity.getPackageManager().getPackageInstaller();
        int id = -1;
        try {
            File file = candidate;
            verify(file, expectedTag, expectedAbi);
            PackageInstaller.SessionParams params = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
            params.setAppPackageName(activity.getPackageName());
            params.setSize(file.length());
            if (Build.VERSION.SDK_INT >= 31) params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_REQUIRED);
            id = installer.createSession(params);
            try (PackageInstaller.Session session = installer.openSession(id);
                 InputStream in = new FileInputStream(file);
                 OutputStream out = session.openWrite("base.apk", 0, file.length())) {
                byte[] buf = new byte[64 * 1024];
                for (int n; (n = in.read(buf)) != -1;) out.write(buf, 0, n);
                session.fsync(out);
            }
            activity.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
                    .putInt("session", id).putString("version", expectedTag.substring(1)).commit();
            Intent result = new Intent(activity, UpdateReceiver.class).setAction(RESULT);
            int flags = PendingIntent.FLAG_UPDATE_CURRENT | (Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0);
            PendingIntent callback = PendingIntent.getBroadcast(activity, id, result, flags);
            try (PackageInstaller.Session session = installer.openSession(id)) { session.commit(callback.getIntentSender()); }
            // PackageInstaller now owns a full staging copy. No downloaded APK remains in user storage.
            file.delete(); candidate = null;
        } catch (Exception e) {
            if (id >= 0) try { installer.abandonSession(id); } catch (RuntimeException ignored) {}
            cache(activity).delete(); candidate = null; clearPending(activity);
            set("error", "Could not prepare the APK for installation.");
        }
    }
    static void clearPending(Context c) {
        c.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().remove("session").remove("version").apply();
        cache(c).delete();
    }
    static void result(Context c, Intent event) {
        int id = event.getIntExtra(PackageInstaller.EXTRA_SESSION_ID, -1);
        if (id < 0 || id != c.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getInt("session", -2)) return;
        int status = event.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
        ApkUpdater a = active;
        if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
            @SuppressWarnings("deprecation") Intent confirm = event.getParcelableExtra(Intent.EXTRA_INTENT);
            if (confirm == null) return;
            confirm.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            if (a != null) {
                a.pendingConfirmation = confirm;
                a.set("confirmation", "Confirm the update in Android’s installer.");
            }
            notify(c, "Confirm ExoMotion update", "Tap to open Android’s installer.", confirm);
            if (a != null && a.activity.updateUiResumed()) {
                try { a.activity.startActivity(confirm); } catch (RuntimeException ignored) {}
            }
        } else if (status == PackageInstaller.STATUS_SUCCESS) {
            clearPending(c);
            notifyInstalled(c);
            if (a != null) a.set("complete", "Update installed. Reopen ExoMotion.");
        } else {
            clearPending(c);
            c.getSystemService(NotificationManager.class).cancel(NOTICE);
            if (a != null) {
                a.pendingConfirmation = null;
                a.set("error", "Installation was cancelled or failed. Your current app is unchanged.");
            }
        }
    }
    static void replaced(Context c) {
        String expected = c.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString("version", "");
        if (!expected.isEmpty()) {
            try {
                PackageInfo current = c.getPackageManager().getPackageInfo(c.getPackageName(), 0);
                if (expected.equals(current.versionName) || (expected + "-debug").equals(current.versionName)) {
                    clearPending(c); notifyInstalled(c);
                }
            } catch (Exception ignored) {}
        }
    }
    private static void notifyInstalled(Context c) {
        Intent launch = c.getPackageManager().getLaunchIntentForPackage(c.getPackageName());
        if (launch != null) notify(c, "ExoMotion updated", "Tap to reopen your projects.", launch);
    }
    private static void notify(Context c, String title, String detail, Intent open) {
        if (Build.VERSION.SDK_INT >= 33 && c.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return;
        try {
            NotificationManager manager = c.getSystemService(NotificationManager.class);
            manager.createNotificationChannel(new NotificationChannel("exomotion-updates", "ExoMotion updates", NotificationManager.IMPORTANCE_DEFAULT));
            PendingIntent action = PendingIntent.getActivity(c, NOTICE, open, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
            Notification notification = new Notification.Builder(c, "exomotion-updates")
                    .setSmallIcon(c.getApplicationInfo().icon).setContentTitle(title).setContentText(detail)
                    .setContentIntent(action).setAutoCancel(true).build();
            manager.notify(NOTICE, notification);
        } catch (RuntimeException ignored) {}
    }
}
