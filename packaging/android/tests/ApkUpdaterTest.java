package com.exomotion;

import java.io.IOException;
import java.net.URL;

/** Host-side pure checks; instrumented Android installation remains device QA. */
public final class ApkUpdaterTest {
    private static void require(boolean ok) { if (!ok) throw new AssertionError(); }
    public static void main(String[] args) throws Exception {
        String[] abi = {"armeabi-v7a", "arm64-v8a", "x86", "x86_64"};
        String[] label = {"32bit", "64bit", "x86", "x86_64"};
        for (int i = 0; i < abi.length; i++) {
            require(ApkUpdater.assetName(abi[i], "org.exocore.exomotion").equals("ExoMotion-" + label[i] + "-release.apk"));
            require(ApkUpdater.assetName(abi[i], "org.exocore.exomotion.debug").equals("ExoMotion-" + label[i] + "-debug.apk"));
        }
        for (String bad : new String[]{"riscv64", "arm", "../x86"}) {
            try { ApkUpdater.assetName(bad, "org.exocore.exomotion"); throw new AssertionError(); }
            catch (IOException expected) {}
        }
        for (String other : new String[]{"com.other", "com.exomotion", "com.exomotion.debug"}) {
            try { ApkUpdater.assetName("x86", other); throw new AssertionError(); }
            catch (IOException expected) {}
        }
        require(ApkUpdater.allowedDownloadHost(new URL("https://api.github.com/repos/Exocore-Organization/ExoMotion/releases/latest"), false));
        require(ApkUpdater.allowedDownloadHost(new URL("https://github.com/Exocore-Organization/ExoMotion/releases/download/v1.1.1/ExoMotion-32bit-release.apk"), true));
        require(ApkUpdater.allowedDownloadHost(new URL("https://release-assets.githubusercontent.com/example"), true));
        require(!ApkUpdater.allowedDownloadHost(new URL("https://github.com.evil.invalid/file"), true));
        require(!ApkUpdater.allowedDownloadHost(new URL("http://github.com/file"), true));
        require(!ApkUpdater.allowedDownloadHost(new URL("https://user@github.com/file"), true));
        require(!ApkUpdater.allowedDownloadHost(new URL("https://github.com:8443/file"), true));
        require(!ApkUpdater.allowedDownloadHost(new URL("https://release-assets.githubusercontent.com/file"), false));
        System.out.println("All updater variant and redirect allowlist checks passed");
    }
}
