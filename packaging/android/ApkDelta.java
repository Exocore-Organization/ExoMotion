package com.exomotion;

import java.io.*;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.Arrays;

/** Byte-for-byte APK reconstruction, not a ZIP rewriter. No large allocations. */
final class ApkDelta {
    static final long MAX_APK = 256L * 1024 * 1024;
    private static final byte[] MAGIC = {'E','X','O','D','L','T','0','1'};
    private static final int BUFFER = 64 * 1024;
    private static final int MAX_OPS = 262144;
    interface Cancellation { boolean cancelled(); }

    private ApkDelta() {}

    /** A full APK may be offered but cannot start until an explicit, one-shot
     * user confirmation. Neither an unavailable delta nor a failed delta
     * returns a full download directly to the automatic updater. */
    static final class FullDownloadGate<T> {
        static final class Offer<T> {
            final T asset;
            final long fullSize, deltaBytes;
            final boolean failed;
            Offer(T asset, long fullSize, long deltaBytes, boolean failed) {
                this.asset = asset; this.fullSize = fullSize;
                this.deltaBytes = deltaBytes; this.failed = failed;
            }
        }
        private Offer<T> pending;
        synchronized Offer<T> offer(T asset, long fullSize, long deltaBytes, boolean failed) {
            if (asset == null || fullSize <= 0 || fullSize > MAX_APK
                    || deltaBytes < 0 || deltaBytes > MAX_APK)
                throw new IllegalArgumentException("Invalid full update offer.");
            pending = new Offer<>(asset, fullSize, deltaBytes, failed);
            return pending;
        }
        synchronized Offer<T> confirm() {
            Offer<T> value = pending; pending = null; return value;
        }
        synchronized void cancel() { pending = null; }
    }
    private static MessageDigest hash() {
        try { return MessageDigest.getInstance("SHA-256"); }
        catch (NoSuchAlgorithmException e) { throw new AssertionError(e); }
    }
    static String hex(byte[] bytes) {
        final char[] digits = "0123456789abcdef".toCharArray();
        char[] chars = new char[bytes.length * 2];
        for (int i = 0; i < bytes.length; i++) {
            chars[2*i] = digits[(bytes[i]&255)>>>4];
            chars[2*i+1] = digits[bytes[i]&15];
        }
        return new String(chars);
    }
    static String sha256(File file, Cancellation cancel) throws IOException {
        if (!file.isFile() || file.length() <= 0 || file.length() > MAX_APK)
            throw new IOException("Input size outside update bounds.");
        MessageDigest digest = hash();
        byte[] buf = new byte[BUFFER];
        long count = 0;
        try (FileInputStream in = new FileInputStream(file)) {
            for (int n; (n = in.read(buf)) != -1;) {
                checkCancel(cancel);
                count += n;
                if(count > MAX_APK) throw new IOException("Input exceeded update bounds.");
                digest.update(buf, 0, n);
            }
        }
        if(count != file.length()) throw new IOException("Input changed while reading.");
        return hex(digest.digest());
    }
    private static void checkCancel(Cancellation cancel) throws InterruptedIOException {
        if (cancel.cancelled()) throw new InterruptedIOException("Cancelled");
    }
    static String name(String apk, String from, String to, String baseSha) throws IOException {
        if (!apk.matches("ExoMotion-(32bit|64bit|x86|x86_64)-(release|debug)[.]apk")
                || !from.matches("v[0-9]+[.][0-9]+[.][0-9]+")
                || !to.matches("v[0-9]+[.][0-9]+[.][0-9]+")
                || !baseSha.matches("[0-9a-f]{64}"))
            throw new IOException("Invalid delta asset name.");
        return prefix(apk, from, to) + baseSha + ".exodelta";
    }
    static String prefix(String apk, String from, String to) {
        return apk.substring(0, apk.length() - 4) + "-" + from + "-to-" + to + "-";
    }
    static boolean worthwhile(long patch, long full) {
        // A patch needs a meaningful download saving after its metadata/IO cost.
        return patch > 0 && full > 0 && full <= MAX_APK && patch <= full * 9 / 10;
    }

    static void apply(File base, File patch, File output, long targetSize, String targetSha,
                      String baseSha, Cancellation cancel) throws IOException {
        if (!base.isFile() || base.length() <= 0 || base.length() > MAX_APK
                || !worthwhile(patch.length(), targetSize)
                || !targetSha.matches("[0-9a-f]{64}") || !baseSha.matches("[0-9a-f]{64}"))
            throw new IOException("Invalid delta bounds or checksums.");
        // Apply only to an exactly matching installed APK, even if it is modified
        // or replaced between metadata lookup and application.
        if (!baseSha.equals(sha256(base, cancel))) throw new IOException("Installed APK does not match delta.");
        if (output.getCanonicalFile().equals(base.getCanonicalFile())
                || output.getCanonicalFile().equals(patch.getCanonicalFile()) || output.exists())
            throw new IOException("Delta output already exists or aliases input.");
        MessageDigest digest = hash();
        byte[] buf = new byte[BUFFER], bytes = new byte[32];
        boolean made = false, complete = false;
        try (RandomAccessFile source = new RandomAccessFile(base, "r");
             DataInputStream in = new DataInputStream(new BufferedInputStream(new FileInputStream(patch), BUFFER))) {
            byte[] magic = new byte[MAGIC.length];
            in.readFully(magic);
            long oldSize = in.readLong(), newSize = in.readLong();
            in.readFully(bytes);
            if (!Arrays.equals(magic, MAGIC) || oldSize != source.length()
                    || newSize != targetSize || !baseSha.equals(hex(bytes)))
                throw new IOException("Delta header does not match installed APK.");
            in.readFully(bytes);
            if (!targetSha.equals(hex(bytes))) throw new IOException("Delta target hash mismatch.");
            if (!output.createNewFile()) throw new IOException("Could not create delta output.");
            made = true;
            try (FileOutputStream target = new FileOutputStream(output)) {
                long count = 0;
                int ops = 0;
                for (;;) {
                    checkCancel(cancel);
                    int op = in.readUnsignedByte();
                    if (op == 255) {
                        if (count != targetSize || in.read() != -1)
                            throw new IOException("Delta output length or trailing bytes invalid.");
                        break;
                    }
                    if (++ops > MAX_OPS || (op != 0 && op != 1)) throw new IOException("Invalid delta operation.");
                    long offset = op == 0 ? in.readLong() : 0;
                    long len = Integer.toUnsignedLong(in.readInt());
                    if (len == 0 || len > targetSize - count ||
                            (op == 0 && (offset < 0 || offset > oldSize || len > oldSize - offset)))
                        throw new IOException("Delta operation exceeded file bounds.");
                    if (op == 0) source.seek(offset);
                    for (long left = len; left > 0;) {
                        checkCancel(cancel);
                        int n = (int)Math.min(left, buf.length);
                        if (op == 0) source.readFully(buf, 0, n); else in.readFully(buf, 0, n);
                        digest.update(buf, 0, n);
                        target.write(buf, 0, n);
                        left -= n;
                    }
                    count += len;
                }
                if (!targetSha.equals(hex(digest.digest()))) throw new IOException("Reconstructed APK checksum mismatch.");
                target.getFD().sync();
            }
            complete = true;
        } finally {
            if (made && !complete) output.delete();
        }
    }
}
