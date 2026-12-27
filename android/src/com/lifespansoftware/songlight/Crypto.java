package com.lifespansoftware.songlight;

import java.io.ByteArrayOutputStream;
import java.math.BigInteger;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.MessageDigest;
import java.security.SecureRandom;
import javax.crypto.Cipher;
import javax.crypto.Mac;
import javax.crypto.spec.GCMParameterSpec;
import javax.crypto.spec.SecretKeySpec;

/** Pairing and encryption. src/remote/crypto.rs is the PC's half and explains it: change them together. */
final class Crypto {
    private static final BigInteger P = new BigInteger("FFFFFFFFFFFFFFFFC90FDAA22168C234C4C6628B80DC1CD129024E088A67CC74020BBEA63B139B22514A08798E3404DDEF9519B3CD3A431B302B0A6DF25F14374FE1356D6D51C245E485B576625E7EC6F44C42E9A637ED6B0BFF5CB6F406B7EDEE386BFB5A899FA5AE9F24117C4B1FE649286651ECE45B3DC2007CB8A163BF0598DA48361C55D39A69163FA8FD24CF5F83655D23DCA3AD961C62F356208552BB9ED529077096966D670C354E4ABC9804F1746C08CA18217C32905E462E36CE3BE39E772C180E86039B2783A2EC07A28FB5C55DF06F4C52C9DE2BCBF6955817183995497CEA956AE515D2261898FA051015728E5A8AACAA68FFFFFFFFFFFFFFFF", 16);
    private static final BigInteger Q = P.shiftRight(1);
    private static final BigInteger TWO = BigInteger.valueOf(2);
    private static final BigInteger M = point("SongLight pairing M");
    private static final BigInteger N = point("SongLight pairing N");
    private static final int SIZE = 256;

    private Crypto() {}

    static byte[] random(int n) {
        byte[] b = new byte[n];
        new SecureRandom().nextBytes(b);
        return b;
    }

    static byte[] utf8(String s) {
        return s.getBytes(StandardCharsets.UTF_8);
    }

    static String hex(byte[] b) {
        StringBuilder s = new StringBuilder();
        for (byte x : b) s.append(Character.forDigit((x >> 4) & 15, 16)).append(Character.forDigit(x & 15, 16));
        return s.toString();
    }

    static byte[] unhex(String s) {
        byte[] b = new byte[s.length() / 2];
        for (int i = 0; i < b.length; i++) b[i] = (byte) Integer.parseInt(s.substring(2 * i, 2 * i + 2), 16);
        return b;
    }

    static byte[] hmac(byte[] key, byte[]... parts) {
        try {
            Mac m = Mac.getInstance("HmacSHA256");
            m.init(new SecretKeySpec(key, "HmacSHA256"));
            for (byte[] p : parts) m.update(p);
            return m.doFinal();
        } catch (GeneralSecurityException e) {
            throw new IllegalStateException(e);
        }
    }

    private static MessageDigest sha() {
        try {
            return MessageDigest.getInstance("SHA-256");
        } catch (GeneralSecurityException e) {
            throw new IllegalStateException(e);
        }
    }

    private static BigInteger wide(String s) {
        ByteArrayOutputStream all = new ByteArrayOutputStream();
        for (int i = 0; i < 9; i++) {
            MessageDigest h = sha();
            h.update((byte) i);
            byte[] part = h.digest(utf8(s));
            all.write(part, 0, part.length);
        }
        return new BigInteger(1, all.toByteArray());
    }

    private static BigInteger point(String label) {
        return wide(label).mod(P).modPow(TWO, P);
    }

    private static byte[] fixed(BigInteger n) {
        byte[] b = n.toByteArray();
        byte[] out = new byte[SIZE];
        int from = Math.max(0, b.length - SIZE);
        System.arraycopy(b, from, out, SIZE - (b.length - from), b.length - from);
        return out;
    }

    /** The phone's side of pairing. */
    static final class Pairing {
        private final String id;
        private final BigInteger w, secret, x;
        private byte[] root;

        Pairing(String id, String code) {
            this.id = id;
            w = wide("SongLight code " + code).mod(Q);
            secret = new BigInteger(1, random(32));
            x = TWO.modPow(secret, P).multiply(M.modPow(w, P)).mod(P);
        }

        byte[] hello() {
            return fixed(x);
        }

        /** Takes the PC's reply and gives the proof to send back. */
        byte[] prove(byte[] reply) throws GeneralSecurityException {
            BigInteger y = new BigInteger(1, reply);
            if (y.compareTo(BigInteger.ONE) <= 0 || y.compareTo(P.subtract(BigInteger.ONE)) >= 0) {
                throw new GeneralSecurityException("Unusable reply");
            }
            BigInteger k = y.multiply(N.modPow(Q.subtract(w), P)).mod(P).modPow(secret.multiply(TWO), P);
            MessageDigest h = sha();
            for (byte[] part : new byte[][] {utf8("SL1"), utf8(id), fixed(x), fixed(y), fixed(k), fixed(w)}) {
                h.update(ByteBuffer.allocate(4).putInt(part.length).array());
                h.update(part);
            }
            root = h.digest();
            return hmac(root, utf8("phone"));
        }

        boolean pcIsRight(byte[] proof, String pcId, String name) {
            return MessageDigest.isEqual(proof, hmac(root, utf8("pc"), utf8(pcId), utf8(name)));
        }

        byte[] key() {
            return hmac(root, utf8("key"));
        }
    }

    /** One direction of a connection. */
    static final class Channel {
        private final SecretKeySpec key;
        private long count;

        private Channel(byte[] key) {
            this.key = new SecretKeySpec(key, "AES");
        }

        private byte[] run(int mode, byte[] data) throws GeneralSecurityException {
            byte[] nonce = ByteBuffer.allocate(12).putInt(0).putLong(count++).array();
            Cipher c = Cipher.getInstance("AES/GCM/NoPadding");
            c.init(mode, key, new GCMParameterSpec(128, nonce));
            return c.doFinal(data);
        }

        byte[] seal(byte[] text) throws GeneralSecurityException {
            return run(Cipher.ENCRYPT_MODE, text);
        }

        byte[] open(byte[] data) throws GeneralSecurityException {
            return run(Cipher.DECRYPT_MODE, data);
        }

        static Channel toPc(byte[] key, byte[] phoneNonce, byte[] pcNonce) {
            return new Channel(hmac(hmac(key, utf8("SL1 session"), phoneNonce, pcNonce), utf8("phone to pc")));
        }

        static Channel fromPc(byte[] key, byte[] phoneNonce, byte[] pcNonce) {
            return new Channel(hmac(hmac(key, utf8("SL1 session"), phoneNonce, pcNonce), utf8("pc to phone")));
        }
    }
}
