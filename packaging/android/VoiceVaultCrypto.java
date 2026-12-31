package com.exomotion;

import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import java.security.KeyStore;
import java.util.Arrays;
import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

/** Shared by the Activity and :mcp Service, with an Android Keystore key.
 * Rust stores only ciphertext in the no-backup private application directory. */
final class VoiceVaultCrypto {
    private static final String ALIAS = "ExoMotion.ElevenLabs.Vault.v1";
    private static final int NONCE_BYTES = 12;
    private static final int MAX = 64 * 1024;

    private static SecretKey key(boolean create) throws Exception {
        KeyStore store = KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        if (store.containsAlias(ALIAS)) {
            java.security.Key existing = store.getKey(ALIAS, null);
            if (!(existing instanceof SecretKey)) throw new SecurityException("Invalid voice vault key");
            return (SecretKey) existing;
        }
        if (!create) throw new SecurityException("Voice vault key unavailable");
        KeyGenerator generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore");
        generator.init(new KeyGenParameterSpec.Builder(ALIAS,
                KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .setRandomizedEncryptionRequired(true)
                .build());
        return generator.generateKey();
    }

    static byte[] seal(byte[] clear) throws Exception {
        if (clear == null || clear.length == 0 || clear.length > MAX - NONCE_BYTES - 16)
            throw new SecurityException("Invalid voice vault size");
        try {
            Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
            cipher.init(Cipher.ENCRYPT_MODE, key(true));
            byte[] nonce = cipher.getIV();
            if (nonce.length != NONCE_BYTES) throw new SecurityException("Invalid vault nonce");
            byte[] encrypted = cipher.doFinal(clear);
            byte[] result = new byte[nonce.length + encrypted.length];
            System.arraycopy(nonce, 0, result, 0, nonce.length);
            System.arraycopy(encrypted, 0, result, nonce.length, encrypted.length);
            return result;
        } finally {
            Arrays.fill(clear, (byte) 0);
        }
    }

    static byte[] open(byte[] encrypted) throws Exception {
        if (encrypted == null || encrypted.length <= NONCE_BYTES + 16 || encrypted.length > MAX)
            throw new SecurityException("Invalid voice vault");
        Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
        cipher.init(Cipher.DECRYPT_MODE, key(false),
                new GCMParameterSpec(128, encrypted, 0, NONCE_BYTES));
        return cipher.doFinal(encrypted, NONCE_BYTES, encrypted.length - NONCE_BYTES);
    }

    private VoiceVaultCrypto() {}
}
