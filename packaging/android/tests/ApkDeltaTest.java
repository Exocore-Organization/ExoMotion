package com.exomotion;

import java.io.*;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.Arrays;

/** Runs the actual Android patch applier on the JVM without an emulator. */
public final class ApkDeltaTest {
    private static void require(boolean ok) { if (!ok) throw new AssertionError(); }
    interface Checked { void run() throws Exception; }
    static void reject(Checked action, File out) throws Exception {
        try { action.run(); throw new AssertionError("Invalid delta accepted"); }
        catch (IOException expected) { require(!out.exists()); }
    }
    static byte[] hash(byte[] b) throws Exception { return MessageDigest.getInstance("SHA-256").digest(b); }
    public static void main(String[] args) throws Exception {
        if (args.length == 3) {
            File base = new File(args[0]), patch = new File(args[1]), target = new File(args[2]);
            File root = Files.createTempDirectory("delta-fixture-").toFile();
            File out = new File(root,"rebuilt.apk");
            long start = System.nanoTime();
            try {
                ApkDelta.apply(base, patch, out, target.length(), ApkDelta.sha256(target, () -> false),
                        ApkDelta.sha256(base, () -> false), () -> false);
                require(out.length() == target.length() && ApkDelta.sha256(out, () -> false).equals(ApkDelta.sha256(target, () -> false)));
                System.out.printf("Verified %d reconstructed bytes in %.2fs; exact match%n", out.length(), (System.nanoTime()-start)/1e9);
            } finally { out.delete(); root.delete(); }
            return;
        }
        // Simulate both automatic paths. An absent exact patch or a failed
        // delta can only offer a full APK; no downloader receives it until
        // an explicit confirmation, and repeated confirmation is a no-op.
        ApkDelta.FullDownloadGate<String> gate = new ApkDelta.FullDownloadGate<>();
        require(gate.confirm() == null);
        ApkDelta.FullDownloadGate.Offer<String> noPatch = gate.offer("official.apk", 46843817L, 0L, false);
        require(noPatch.fullSize == 46843817L && noPatch.deltaBytes == 0L && !noPatch.failed);
        gate.cancel();
        require(gate.confirm() == null);
        ApkDelta.FullDownloadGate.Offer<String> failedPatch = gate.offer("official.apk", 46843817L, 11546673L, true);
        require(failedPatch.failed && failedPatch.deltaBytes == 11546673L);
        // Cancellation after a failed patch also leaves no authorized full download.
        gate.cancel();
        require(gate.confirm() == null);
        gate.offer("verified-target.apk", 46843817L, 4000000L, true);
        require(gate.confirm().asset.equals("verified-target.apk"));
        require(gate.confirm() == null);
        gate.offer("verified-target.apk", 46843817L, 0L, false);
        require(gate.confirm().fullSize == 46843817L);
        require(gate.confirm() == null);
        Path root = Files.createTempDirectory("exodelta-test-");
        File base = root.resolve("old.apk").toFile(), patch = root.resolve("test.exodelta").toFile(),
                out = root.resolve("new.apk").toFile();
        byte[] old = new byte[20_000], next = new byte[20_001];
        new java.util.Random(43).nextBytes(old);
        next[0] = 12; System.arraycopy(old, 0, next, 1, old.length);
        Files.write(base.toPath(), old);
        byte[] valid;
        try (ByteArrayOutputStream bytes = new ByteArrayOutputStream(); DataOutputStream d = new DataOutputStream(bytes)) {
            d.writeBytes("EXODLT01"); d.writeLong(old.length); d.writeLong(next.length);
            d.write(hash(old)); d.write(hash(next));
            d.writeByte(1); d.writeInt(1); d.writeByte(12);
            d.writeByte(0); d.writeLong(0); d.writeInt(old.length);
            d.writeByte(255);
            valid = bytes.toByteArray();
        }
        String baseHash = ApkDelta.hex(hash(old)), nextHash = ApkDelta.hex(hash(next));
        Checked apply = () -> ApkDelta.apply(base, patch, out, next.length, nextHash, baseHash, () -> false);
        try {
            Files.write(patch.toPath(), valid); apply.run();
            require(Arrays.equals(Files.readAllBytes(out.toPath()), next));
            require(out.delete());
            // Wrong version and variant cannot match the deterministic asset name.
            require(!ApkDelta.name("ExoMotion-64bit-release.apk", "v1.1.1", "v1.1.3", baseHash)
                    .equals(ApkDelta.name("ExoMotion-64bit-release.apk", "v1.1.2", "v1.1.3", baseHash)));
            require(!ApkDelta.name("ExoMotion-32bit-release.apk", "v1.1.2", "v1.1.3", baseHash)
                    .equals(ApkDelta.name("ExoMotion-64bit-release.apk", "v1.1.2", "v1.1.3", baseHash)));
            require(!ApkDelta.worthwhile(next.length - 1, next.length));
            // Every type of corrupt patch must fail without leaving an APK.
            for (int pos : new int[]{0, 9, 18, 24, 56, 88, 93, 95, 103, valid.length - 1}) {
                byte[] corrupt = valid.clone(); corrupt[pos] ^= 127;
                Files.write(patch.toPath(), corrupt); reject(apply,out);
            }
            Files.write(patch.toPath(), Arrays.copyOf(valid, valid.length - 1)); reject(apply,out);
            Files.write(patch.toPath(), Arrays.copyOf(valid, valid.length + 1)); reject(apply,out);
            Files.write(patch.toPath(), valid);
            byte[] wrong = old.clone(); wrong[2] ^= 1; Files.write(base.toPath(), wrong); reject(apply,out);
            Files.write(base.toPath(), old);
            reject(() -> ApkDelta.apply(base, patch, out, next.length, baseHash, baseHash, () -> false),out);
            final int[] polls = {0};
            reject(() -> ApkDelta.apply(base, patch, out, next.length, nextHash, baseHash, () -> ++polls[0] > 3),out);
            Files.write(out.toPath(), new byte[]{42});
            try { apply.run(); throw new AssertionError(); } catch (IOException expected) {}
            require(Files.readAllBytes(out.toPath())[0] == 42);
            try { ApkDelta.name("ExoMotion-64bit-release.apk", "../v1.1.2","v1.1.3",baseHash); throw new AssertionError(); }
            catch (IOException expected) {}
            System.out.println("APK delta bounds, cancellation, identity, corruption, naming and consent-only full fallback checks passed");
        } finally { out.delete(); patch.delete(); base.delete(); root.toFile().delete(); }
    }
}
