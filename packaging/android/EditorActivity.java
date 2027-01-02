package com.exomotion;

import android.Manifest;
import android.app.NativeActivity;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.ClipboardManager;
import android.content.ComponentName;
import android.content.Context;
import android.content.ServiceConnection;
import android.os.Binder;
import android.os.Parcel;
import android.os.RemoteException;
import android.content.pm.PackageManager;
import android.graphics.drawable.Icon;
import android.os.Build;
import android.os.IBinder;
import android.os.PersistableBundle;
import android.widget.Toast;
import android.view.View;
import android.view.WindowInsets;
import android.view.DisplayCutout;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import javax.net.ssl.HttpsURLConnection;
import android.content.ClipData;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.provider.OpenableColumns;
import android.system.Os;
import java.io.*;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.atomic.AtomicReference;

/** Native editor with a scoped Storage Access Framework document picker. */
public final class EditorActivity extends NativeActivity {
    private final ApkUpdater updater = new ApkUpdater(this);
    boolean updateUiResumed() { return resumed && !isFinishing() && !isDestroyed(); }
    public void startAppUpdate(String version, String abi) { updater.start(version, abi); }
    public String appUpdateStatus() { return updater.status(); }
    public void cancelAppUpdate() { updater.cancel(); }
    public void installAppUpdate() { updater.requestInstall(); }
    public void confirmFullAppUpdate() { updater.confirmFullDownload(); }
    private final ExportFiles exports = new ExportFiles(this);
    private final EffectFiles effectFiles = new EffectFiles(this);
    public String effectsScan() { return effectFiles.scan(); }
    public byte[] voiceVaultSeal(byte[] bytes) throws Exception { return VoiceVaultCrypto.seal(bytes); }
    public byte[] voiceVaultOpen(byte[] bytes) throws Exception { return VoiceVaultCrypto.open(bytes); }
    public String effectsInstall(byte[] archive,String expected) { return effectFiles.install(archive,expected); }
    public void effectsEnsureAccess() { effectFiles.ensureAccess(); }
    public void effectsExport(byte[] archive,String name) { effectFiles.exportPackage(archive,name); }
    public void voiceBackupExport(byte[] archive,String name) { effectFiles.exportVoiceBackup(archive,name); }

    public String publishExport(String path,String name) { return exports.publish(path,name); }
    static { System.loadLibrary("exomotion_app"); }
    public Object openVideoReader(String path, int width, int height, double constantFps) throws IOException {
        return new VideoReader(path, width, height, constantFps);
    }
    public Object openVideoWriter(String path, int w, int h, float fps, String audio, boolean copy) throws IOException {
        return new VideoWriter(path, w, h, fps, audio, copy);
    }
    public void showExports() {
        Intent folder = new Intent(Intent.ACTION_VIEW);
        folder.setDataAndType(android.provider.DocumentsContract.buildDocumentUri(
            "com.android.externalstorage.documents","primary:DCIM/ExoMotion"),
            android.provider.DocumentsContract.Document.MIME_TYPE_DIR);
        startActivity(folder);
    }
    // Read Android's device report before wgpu loads any vendor drivers.
    public int graphicsProfile() {
        android.app.ActivityManager manager = getSystemService(android.app.ActivityManager.class);
        android.app.ActivityManager.MemoryInfo memory = new android.app.ActivityManager.MemoryInfo();
        manager.getMemoryInfo(memory);
        boolean vulkan = getPackageManager().hasSystemFeature(
                PackageManager.FEATURE_VULKAN_HARDWARE_VERSION, 0x00401000);
        int version = manager.getDeviceConfigurationInfo().reqGlEsVersion;
        boolean gles = version >= 0x00030000 || version == 0;
        boolean constrained = manager.isLowRamDevice() || memory.lowMemory
                || Runtime.getRuntime().availableProcessors() <= 2;
        return (vulkan ? 1 : 0) | (gles ? 2 : 0) | (constrained ? 4 : 0);
    }

    // One snapshot per second while the editor is rendering.
    public long[] previewHealth() {
        android.app.ActivityManager.MemoryInfo memory = new android.app.ActivityManager.MemoryInfo();
        getSystemService(android.app.ActivityManager.class).getMemoryInfo(memory);
        android.os.PowerManager power = getSystemService(android.os.PowerManager.class);
        boolean hot = Build.VERSION.SDK_INT >= 29 && power != null
                && power.getCurrentThermalStatus() >= android.os.PowerManager.THERMAL_STATUS_SEVERE;
        return new long[] {memory.totalMem, memory.availMem, memory.lowMemory ? 1 : 0, hot ? 1 : 0};
    }

    public void startupFailed() {
        runOnUiThread(() -> {
            Toast.makeText(this, "Could not start ExoMotion. Check available memory and graphics support.",
                    Toast.LENGTH_LONG).show();
            finish();
        });
    }

    private native void bind(boolean attach);
    private native void safeArea(int left, int top, int right, int bottom);

    // NativeActivity draws into the entire window surface. Padding a child view
    // doesn't move that surface or its hit targets. Give egui the actual insets.
    @SuppressWarnings("deprecation")
    private void configureSafeArea() {
        View decor = getWindow().getDecorView();
        if (Build.VERSION.SDK_INT >= 30) {
            getWindow().setDecorFitsSystemWindows(false);
        } else {
            decor.setSystemUiVisibility(decor.getSystemUiVisibility()
                    | View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                    | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
        }
        decor.setOnApplyWindowInsetsListener((view, insets) -> {
            if (Build.VERSION.SDK_INT >= 30) {
                android.graphics.Insets safe = insets.getInsets(WindowInsets.Type.systemBars()
                        | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime()
                        | WindowInsets.Type.mandatorySystemGestures());
                safeArea(safe.left, safe.top, safe.right, safe.bottom);
            } else {
                DisplayCutout cut = insets.getDisplayCutout();
                safeArea(Math.max(insets.getSystemWindowInsetLeft(), cut == null ? 0 : cut.getSafeInsetLeft()),
                         Math.max(insets.getSystemWindowInsetTop(), cut == null ? 0 : cut.getSafeInsetTop()),
                         Math.max(insets.getSystemWindowInsetRight(), cut == null ? 0 : cut.getSafeInsetRight()),
                         Math.max(insets.getSystemWindowInsetBottom(), cut == null ? 0 : cut.getSafeInsetBottom()));
            }
            return view.onApplyWindowInsets(insets);
        });
        decor.requestApplyInsets();
    }

    private final AtomicReference<Choice> pending = new AtomicReference<>();
    private static final int REQUEST = 81;
    private static final int NOTIFICATIONS = 82;
    private static native void checkpoint();
    private static native void serviceState(boolean available, boolean foreground);
    private static native boolean startListener(McpService service);
    private static native void stopListener();
    private static native String tunnelCommand(int action);
    private static final int CONTROL = IBinder.FIRST_CALL_TRANSACTION;
    private static final int STATUS = CONTROL + 1;
    private static final int PET = CONTROL + 2;
    static native String petPhase();
    static native int[] petPixels(String phase, int frame);
    private boolean pendingPetPermission;
    private File petMarker() { return new File(getFilesDir(), "exo-fox-overlay-enabled"); }
    public boolean isOutsidePetEnabled() {
        return petMarker().isFile() && android.provider.Settings.canDrawOverlays(this);
    }
    public void setOutsidePet(boolean enabled) {
        runOnUiThread(() -> {
            if (isFinishing() || isDestroyed()) return;
            if (!enabled) { petMarker().delete(); pendingPetPermission=false; sendPetVisibility(false); return; }
            if (!android.provider.Settings.canDrawOverlays(this)) {
                try {
                    pendingPetPermission=true;
                    startActivity(new Intent(android.provider.Settings.ACTION_MANAGE_OVERLAY_PERMISSION,
                            Uri.parse("package:"+getPackageName())));
                } catch (RuntimeException e) {
                    pendingPetPermission=false;
                    Toast.makeText(this,"Floating fox permission unavailable",Toast.LENGTH_SHORT).show();
                }
                return;
            }
            enableOutsidePet();
        });
    }
    private void enableOutsidePet() {
        try {
            petMarker().createNewFile();
            requested=true;
            explicitNotificationRequest=true;
            startKeepAlive();
        } catch (IOException e) {
            Toast.makeText(this,"Could not remember floating fox setting",Toast.LENGTH_SHORT).show();
        }
    }
    private void sendPetVisibility(boolean outside) {
        if (mcp==null) return;
        try { transact(PET,outside?1:0); } catch(RemoteException ignored) {}
    }
    private static final String DESCRIPTOR = "com.exomotion.McpService";
    private volatile IBinder mcp;
    private boolean bound, requested = true, foreground, starting, explicitNotificationRequest;
    private final ServiceConnection connection = new ServiceConnection() {
        @Override public void onServiceConnected(ComponentName name, IBinder binder) {
            mcp = binder;
            refreshService();
            if (requested) startKeepAlive();
            sendPetVisibility(!resumed && isOutsidePetEnabled());
        }
        @Override public void onServiceDisconnected(ComponentName name) {
            mcp = null;
            foreground = starting = false;
            serviceState(false, false);
        }
    };

    // The private MCP link crosses only a private, same-UID Binder.
    public String requestTunnel(int action) throws RemoteException {
        return transact(CONTROL, action);
    }
    private String transact(int code, int action) throws RemoteException {
        IBinder binder = mcp;
        if (binder == null) throw new RemoteException("MCP service disconnected");
        Parcel in = Parcel.obtain(), out = Parcel.obtain();
        try {
            in.writeInterfaceToken(DESCRIPTOR);
            in.writeInt(action);
            if (!binder.transact(code, in, out, 0)) throw new RemoteException("MCP unavailable");
            out.readException();
            return out.readString();
        } finally {
            out.recycle();
            in.recycle();
        }
    }
    private void refreshService() {
        try {
            String status = transact(STATUS, 0);
            foreground = "foreground".equals(status);
            serviceState(!"offline".equals(status), foreground);
        } catch (RemoteException e) {
            foreground = false;
            serviceState(false, false);
        }
    }
    private boolean resumed, askingPermission;
    private static final String RELEASES = "https://github.com/Exocore-Organization/ExoMotion/releases";

    private static void configureStorage(Context context) {
        try {
            // The two APKs own different libraries. Never reuse the other app's MCP listener.
            if ((context.getApplicationInfo().flags & android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0) {
                Os.setenv("EXOMOTION_MCP_PORT", "20344", true);
            }
            File base = context.getExternalFilesDir(null);
            if (base == null) base = context.getFilesDir();
            Os.setenv("EXOMOTION_PROJECTS_DIR", new File(base, "exocore/ExoMotion").getPath(), true);
            Os.setenv("EXOMOTION_NATIVE_LIB_DIR", context.getApplicationInfo().nativeLibraryDir, true);
            Os.setenv("TMPDIR", context.getCacheDir().getPath(), true);
        } catch (android.system.ErrnoException e) {
            throw new IllegalStateException("Cannot configure project storage", e);
        }
    }

    @Override protected void onCreate(Bundle saved) {
        configureStorage(this);
        bound = bindService(new Intent(this, McpService.class), connection, BIND_AUTO_CREATE);
        bind(true);
        super.onCreate(saved);
        updater.cleanupStaleDownload();
        configureSafeArea();
    }

    @Override protected void onDestroy() {
        if (bound) unbindService(connection);
        mcp = null;
        exports.cancel();
        bind(false);
        Choice choice = pending.getAndSet(null);
        if (choice != null) choice.ready.countDown();
        // NativeActivity waits for the native loop here. winit 0.30 ignores
        // Destroy and only supports one event loop per VM. Retire this UI
        // process after the pause checkpoint, even if native teardown stalls.
        // The :mcp service lives in its own process and never runs this code.
        Thread teardown = new Thread(() -> {
            android.os.SystemClock.sleep(1500);
            android.os.Process.killProcess(android.os.Process.myPid());
        }, "Editor teardown");
        teardown.start();
        super.onDestroy();
        android.os.Process.killProcess(android.os.Process.myPid());
    }

    @Override protected void onResume() {
        super.onResume();
        resumed = true;
        sendPetVisibility(false);
        if (pendingPetPermission) {
            pendingPetPermission=false;
            if (android.provider.Settings.canDrawOverlays(this)) enableOutsidePet();
        }
        updater.resumed();
        if (mcp != null) refreshService();
        if (requested) startKeepAlive();
    }

    @Override protected void onPause() {
        resumed = false;
        sendPetVisibility(isOutsidePetEnabled());
        checkpoint();
        super.onPause();
    }

    public void setKeepAlive(boolean enable) {
        runOnUiThread(() -> {
            if (isFinishing() || isDestroyed()) return;
            if (!enable) {
                stopKeepAlive();
                return;
            }
            requested = true;
            explicitNotificationRequest = true;
            startKeepAlive();
        });
    }

    private void stopKeepAlive() {
        requested = false;
        starting = foreground = false;
        if (mcp != null) {
            try { transact(STATUS, -1); } catch (RemoteException ignored) {}
            refreshService();
        }
    }

    private void startKeepAlive() {
        if (!resumed || askingPermission || foreground || starting || mcp == null) return;
        try {
            if (Build.VERSION.SDK_INT >= 33 && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS)
                    != PackageManager.PERMISSION_GRANTED) {
                if (!explicitNotificationRequest && getPreferences(MODE_PRIVATE).getBoolean("notificationPrompted", false)) {
                    stopKeepAlive();
                    return;
                }
                explicitNotificationRequest = false;
                getPreferences(MODE_PRIVATE).edit().putBoolean("notificationPrompted", true).apply();
                askingPermission = true;
                requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, NOTIFICATIONS);
                return;
            }
            starting = true;
            startForegroundService(new Intent(this, McpService.class));
            getWindow().getDecorView().postDelayed(() -> {
                starting = false;
                if (mcp != null) refreshService();
            }, 500);
        } catch (RuntimeException e) {
            askingPermission = false;
            stopKeepAlive();
            Toast.makeText(this, "Could not keep MCP active in the background", Toast.LENGTH_LONG).show();
        }
    }

    @Override public void onRequestPermissionsResult(int code, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(code, permissions, results);
        if (code != NOTIFICATIONS) return;
        askingPermission = false;
        if (!requested) return;
        if (results.length > 0 && results[0] == PackageManager.PERMISSION_GRANTED) {
            startKeepAlive();
        } else {
            stopKeepAlive();
            Toast.makeText(this, "Allow notifications to keep MCP active in the background",
                    Toast.LENGTH_LONG).show();
        }
    }

    /** The foreground process owns the listener, video codecs and temporary tunnel.
     * Binding alone keeps local editing available without notification permission. */
    public static final class McpService extends Service {
        private static final String CHANNEL = "mcp";
        private static final String STOP = "org.exocore.exomotion.FORCE_CLOSE";
        private volatile boolean online, running;
        private PetOverlay pet;
        private boolean petOutside;
        private final ExportFiles exports = new ExportFiles(this);
        private final EffectFiles effectFiles = new EffectFiles(this);
        public String effectsScan() { return effectFiles.scan(); }
        public byte[] voiceVaultSeal(byte[] bytes) throws Exception { return VoiceVaultCrypto.seal(bytes); }
        public byte[] voiceVaultOpen(byte[] bytes) throws Exception { return VoiceVaultCrypto.open(bytes); }
        public String effectsInstall(byte[] archive,String expected) { return effectFiles.install(archive,expected); }

        public void downloadTemplateFile(String endpoint, String path, long limit) throws IOException {
            TemplateFetch.download(this,endpoint,path,limit);
        }
        public String publishExport(String path, String name) { return exports.publish(path, name); }
        public Object openVideoReader(String path, int w, int h, double fps) throws IOException {
            return new VideoReader(path, w, h, fps);
        }
        public Object openVideoWriter(String path, int w, int h, float fps, String audio, boolean copy)
                throws IOException {
            return new VideoWriter(path, w, h, fps, audio, copy);
        }

        @Override public void onCreate() {
            super.onCreate();
            configureStorage(this);
            online = startListener(this);
            pet = new PetOverlay(this);
        }
        private final Binder control = new Binder() {
            @Override protected boolean onTransact(int code, Parcel data, Parcel reply, int flags)
                    throws RemoteException {
                if (code != CONTROL && code != STATUS && code != PET) return super.onTransact(code, data, reply, flags);
                if (Binder.getCallingUid() != android.os.Process.myUid()) throw new SecurityException();
                data.enforceInterface(DESCRIPTOR);
                int action = data.readInt();
                if (code == PET) {
                    new android.os.Handler(getMainLooper()).post(() -> { petOutside=action==1; if(pet!=null) {if(petOutside && running) pet.show(); else pet.hide();} });
                    reply.writeNoException(); reply.writeString("ok"); return true;
                }
                if (code == STATUS && action == -1) {
                    running = false;
                    new android.os.Handler(getMainLooper()).post(() -> {if(pet!=null)pet.hide();});
                    stopForeground(STOP_FOREGROUND_REMOVE);
                    stopSelf();
                }
                reply.writeNoException();
                reply.writeString(code == CONTROL ? tunnelCommand(action)
                        : !online ? "offline" : running ? "foreground" : "bound");
                return true;
            }
        };
        @Override public IBinder onBind(Intent intent) { return control; }

        private void shutdown() {
            if (online) {
                online = false;
                stopListener();
            }
            running = false;
            if(pet!=null)pet.hide();
            stopForeground(STOP_FOREGROUND_REMOVE);
        }

        @Override public int onStartCommand(Intent intent, int flags, int id) {
            if (intent != null && STOP.equals(intent.getAction())) {
                shutdown();
                for (android.app.ActivityManager.AppTask task :
                        getSystemService(android.app.ActivityManager.class).getAppTasks()) {
                    task.finishAndRemoveTask();
                }
                stopSelf();
                return START_NOT_STICKY;
            }
            if (intent == null || !online) {
                stopSelf(id);
                return START_NOT_STICKY;
            }
            try {
                NotificationManager manager = getSystemService(NotificationManager.class);
                manager.createNotificationChannel(new NotificationChannel(
                        CHANNEL, "MCP background editing", NotificationManager.IMPORTANCE_LOW));
                if (!manager.areNotificationsEnabled() ||
                        manager.getNotificationChannel(CHANNEL).getImportance() == NotificationManager.IMPORTANCE_NONE) {
                    throw new IllegalStateException("MCP notification disabled");
                }
                int options = PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT;
                PendingIntent open = PendingIntent.getActivity(this, 0, new Intent(this, EditorActivity.class)
                        .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_CLEAR_TOP), options);
                PendingIntent stop = PendingIntent.getService(this, 1,
                        new Intent(this, McpService.class).setAction(STOP), options);
                int icon = getResources().getIdentifier("ic_mcp", "drawable", getPackageName());
                if (icon == 0) icon = android.R.drawable.ic_dialog_info;
                Notification note = new Notification.Builder(this, CHANNEL)
                        .setSmallIcon(icon)
                        .setContentTitle("ExoMotion MCP")
                        .setContentText("Background editing is active")
                        .setContentIntent(open)
                        .setOngoing(true)
                        .setOnlyAlertOnce(true)
                        .setCategory(Notification.CATEGORY_SERVICE)
                        .addAction(new Notification.Action.Builder(Icon.createWithResource(this, icon),
                                "Force close", stop).build())
                        .build();
                startForeground(82, note);
                running = true;
                if(petOutside && pet!=null)pet.show();
            } catch (RuntimeException e) {
                running = false;
                stopSelf(id);
                Toast.makeText(this, "MCP keep-alive unavailable. Check notification settings.",
                        Toast.LENGTH_LONG).show();
            }
            return START_NOT_STICKY;
        }

        @Override public void onDestroy() {
            shutdown();
            super.onDestroy();
        }
    }

    public void copyText(String text) {
        ClipData clip = ClipData.newPlainText("ExoMotion MCP", text);
        PersistableBundle extras = new PersistableBundle();
        extras.putBoolean("android.content.extra.IS_SENSITIVE", true);
        clip.getDescription().setExtras(extras);
        getSystemService(ClipboardManager.class).setPrimaryClip(clip);
    }

    /** Explicit foreground paste only. Never resolve clipboard URIs/intents. */
    public String readClipboardText() {
        if (!hasWindowFocus()) return null;
        ClipboardManager manager = getSystemService(ClipboardManager.class);
        if (manager == null) return null;
        ClipData clip = manager.getPrimaryClip();
        if (clip == null || clip.getItemCount() == 0) return null;
        CharSequence text = clip.getItemAt(0).getText();
        if (text == null || text.length() > 512) return null;
        return text.toString();
    }

    public void openRelease(String url) {
        if (!url.equals(RELEASES) && !url.equals(RELEASES + "/latest")
                && !(url.startsWith(RELEASES + "/tag/v") && url.substring(RELEASES.length() + 6)
                         .matches("[0-9]+[.][0-9]+[.][0-9]+"))) {
            throw new IllegalArgumentException("Invalid release URL");
        }
        startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)).addCategory(Intent.CATEGORY_BROWSABLE));
    }

    public void openOfficialLink(String url) {
        if (!url.equals("https://exocore-docs.vercel.app/")
                && !url.equals("https://youtube.com/@exocoreai?si=2YpsWw5sGXmc74QG")
                && !url.equals("https://www.facebook.com/share/1CdhZpRXpw/")
                && !url.equals("https://tiktok.com/@exocoreai")
                && !url.equals("https://discord.gg/TWkKNPVVJF")) {
            throw new IllegalArgumentException("Invalid official link");
        }
        startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)).addCategory(Intent.CATEGORY_BROWSABLE));
    }

    // Called from a Rust worker. Never trust a redirect or allocate based on a remote length.
    public void downloadTemplateFile(String endpoint, String path, long limit) throws IOException {
        TemplateFetch.download(this,endpoint,path,limit);
    }

    public String latestRelease() throws IOException {
        URL url = new URL("https://api.github.com/repos/Exocore-Organization/ExoMotion/releases/latest");
        return fetch(url, false, 256 * 1024);
    }

    public String checkTunnel(String endpoint) throws IOException {
        if (!endpoint.matches("https://[a-z0-9-]+[.]trycloudflare[.]com/s/[0-9a-f]{64}/mcp")) {
            throw new IOException("Invalid MCP tunnel");
        }
        return fetch(new URL(endpoint), true, 4096);
    }

    private String fetch(URL url, boolean testMcp, int limit) throws IOException {
        HttpsURLConnection conn = (HttpsURLConnection) url.openConnection();
        try {
            conn.setConnectTimeout(6000);
            conn.setReadTimeout(6000);
            conn.setInstanceFollowRedirects(false);
            conn.setRequestProperty("User-Agent", "ExoMotion-Android");
            conn.setUseCaches(false);
            if (!testMcp) {
                conn.setRequestProperty("Accept", "application/vnd.github+json");
            } else {
                byte[] ping = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}".getBytes(StandardCharsets.UTF_8);
                conn.setRequestMethod("POST");
                conn.setRequestProperty("Content-Type", "application/json");
                conn.setRequestProperty("Accept", "application/json, text/event-stream");
                conn.setDoOutput(true);
                conn.setFixedLengthStreamingMode(ping.length);
                try (OutputStream out = conn.getOutputStream()) {
                    out.write(ping);
                }
            }
            if (conn.getResponseCode() != 200) throw new IOException("Service unavailable");
            try (InputStream in = conn.getInputStream()) {
                ByteArrayOutputStream bytes = new ByteArrayOutputStream();
                byte[] block = new byte[8192];
                for (int n; (n = in.read(block)) != -1;) {
                    if (bytes.size() + n > limit) throw new IOException("Oversized response");
                    bytes.write(block, 0, n);
                }
                return bytes.toString(StandardCharsets.UTF_8.name());
            }
        } finally {
            conn.disconnect();
        }
    }

    private static final class Choice {
        final CountDownLatch ready = new CountDownLatch(1);
        Intent result;
        String error;
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request == ApkUpdater.UNKNOWN_SOURCES) updater.resumed();
        exports.result(request, result, data);
        effectFiles.result(request,result,data);
        Choice choice = pending.get();
        if (request == REQUEST && choice != null) {
            if (result == RESULT_OK) choice.result = data;
            choice.ready.countDown();
        }
    }

    // Size from a document provider is optional. Always enforce the same
    // budget again against the bytes actually read.
    static final class PickerBudget {
        static String selectionError(String kind, long selected, long limit, long available, boolean known) {
            String stage = kind.equals("model") ? "Model staging" : "Selection (" + kind + ")";
            String size = (known ? "" : "at least ") + selected + " bytes";
            if (selected > limit) return stage + " exceeds the import limit: " + size + ", allowed " + limit
                    + " bytes. " + (kind.equals("media") || kind.equals("image")
                        ? "For GLB and other models use 3D > Import model. Otherwise select fewer or smaller files."
                        : "Select fewer or smaller files.");
            if (selected > available) return stage + ": insufficient temporary storage for " + size
                    + ". Available after reserve: " + available + " bytes. Free space and retry.";
            return null;
        }
    }

    // Called on a Rust worker thread. Only dispatching the Intent needs the UI thread.
    public String pick(String kind, boolean multiple, String folder) {
        Choice choice = new Choice();
        if (!pending.compareAndSet(null, choice)) return "A picker is already open";
        try {
            Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE);
            intent.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, multiple);
            intent.setType("*/*");
            switch (kind) {
                case "media":
                    intent.putExtra(Intent.EXTRA_MIME_TYPES, new String[]{"image/*", "video/mp4"});
                    break;
                case "image": intent.setType("image/*"); break;
                case "audio": intent.setType("audio/*"); break;
                case "zip": intent.setType("application/zip"); break;
            }
            runOnUiThread(() -> {
                if (isDestroyed() || isFinishing()) { choice.ready.countDown(); return; }
                try { startActivityForResult(intent, REQUEST); }
                catch (RuntimeException e) {
                    choice.error = "Could not open the file manager";
                    choice.ready.countDown();
                }
            });
            choice.ready.await();
            if (choice.error != null) return choice.error;
            if (choice.result == null) return "";
            ClipData items = choice.result.getClipData();
            int count = items == null ? 1 : items.getItemCount();
            if (count > (multiple ? 16 : 1)) return "Too many files selected";
            final long limit = kind.equals("model") ? Long.MAX_VALUE
                    : kind.equals("voice_backup") ? 131072L
                    : (kind.equals("zip") ? 64 : kind.equals("font") ? 12 : 20) * 1048576L;
            final long available = Math.max(0L, new File(folder).getUsableSpace() - (128L << 20));
            long total = 0;
            String[] names = new String[count];
            long reported = 0;
            boolean known = true;
            byte[] buffer = new byte[65536];
            for (int i = 0; i < count; i++) {
                Uri uri = items == null ? choice.result.getData() : items.getItemAt(i).getUri();
                if (uri == null || !"content".equals(uri.getScheme())) return "Choose a document";
                String name;
                try (Cursor cursor = getContentResolver().query(uri,
                        new String[]{OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE}, null, null, null)) {
                    if (cursor == null || !cursor.moveToFirst()) return "Missing file name";
                    name = cursor.getString(0);
                    int col = cursor.getColumnIndex(OpenableColumns.SIZE);
                    long size = col < 0 || cursor.isNull(col) ? -1 : cursor.getLong(col);
                    if (size < 0) known = false;
                    else reported = reported > Long.MAX_VALUE - size ? Long.MAX_VALUE : reported + size;

                }
                if (name == null || name.isEmpty() || name.equals(".") || name.equals("..")
                        || name.contains("/") || name.contains("\\")) return "Invalid file name";
                names[i] = name;
            }
            String problem = PickerBudget.selectionError(kind, reported, limit, available, known);
            if (problem != null) return problem;
            for (int i = 0; i < count; i++) {
                Uri uri = items == null ? choice.result.getData() : items.getItemAt(i).getUri();
                String name = names[i];
                File dir = new File(folder, Integer.toString(i));
                if (!dir.mkdir()) return "Cannot stage file";
                try (InputStream in = getContentResolver().openInputStream(uri);
                     OutputStream out = new FileOutputStream(new File(dir, name))) {
                    if (in == null) return "Cannot read document";
                    for (int n; (n = in.read(buffer)) != -1;) {
                        if (Thread.currentThread().isInterrupted()) return "Import interrupted";
                        total += n;
                        problem = PickerBudget.selectionError(kind, total, limit, available, false);
                        if (problem != null) return problem;
                        out.write(buffer, 0, n);
                    }
                }
            }
            return "";
        } catch (SecurityException e) {
            return "Document permission expired. Select the files again.";
        } catch (IOException | RuntimeException e) {
            return "Could not stage " + kind + ". Check file access and temporary space, then retry.";
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return "Import interrupted";
        } finally {
            pending.compareAndSet(choice, null);
        }
    }
}
