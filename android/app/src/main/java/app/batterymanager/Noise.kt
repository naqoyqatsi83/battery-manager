package app.batterymanager

import java.security.GeneralSecurityException
import java.security.KeyFactory
import java.security.KeyPair
import java.security.KeyPairGenerator
import java.security.MessageDigest
import java.security.spec.X509EncodedKeySpec
import javax.crypto.Cipher
import javax.crypto.KeyAgreement
import javax.crypto.Mac
import javax.crypto.spec.IvParameterSpec
import javax.crypto.spec.SecretKeySpec

/**
 * The answering side of Noise_NNpsk0_25519_ChaChaPoly_SHA256 (https://noiseprotocol.org/noise.html). The names follow the
 * specification. The computer's side is the Rust crate `snow`; tools/pretend.sh lets the two talk to each other.
 * Every wrong or changed message is a GeneralSecurityException.
 */
class Noise(psk: ByteArray, prologue: ByteArray) {
    private var h = sha256(NAME)      // longer than 32 bytes, so its hash
    private var ck = h
    private var cipher: Box? = null
    private var theirs = ByteArray(0)

    init {
        mixHash(prologue)
        val (c, tempH, tempK) = hkdf(ck, psk)
        ck = c; mixHash(tempH); cipher = Box(tempK)
    }

    /** First message: their one-time key and what they say with it. */
    fun read(message: ByteArray): ByteArray {
        if (message.size < 48) throw GeneralSecurityException("too short")
        theirs = message.copyOf(32)
        mixHash(theirs); mixKey(theirs)
        return message.copyOfRange(32, message.size).let { c -> cipher!!.open(c, h).also { mixHash(c) } }
    }

    /** Second message: our one-time key and our answer. Then both have the keys for everything after it. */
    fun write(payload: ByteArray): Pair<ByteArray, Channel> {
        val ours = KeyPairGenerator.getInstance("XDH").generateKeyPair()
        val raw = ours.public.encoded.let { it.copyOfRange(it.size - 32, it.size) }
        mixHash(raw); mixKey(raw)
        mixKey(agree(ours, theirs))
        val c = cipher!!.seal(payload, h)
        mixHash(c)
        val (k1, k2) = hkdf(ck, ByteArray(0))
        return raw + c to Channel(incoming = Box(k1), outgoing = Box(k2))
    }

    private fun mixHash(b: ByteArray) { h = sha256(h, b) }
    private fun mixKey(b: ByteArray) { val (c, k) = hkdf(ck, b); ck = c; cipher = Box(k) }

    class Channel(private val incoming: Box, private val outgoing: Box) {
        fun seal(text: String) = outgoing.seal(text.toByteArray(), NOTHING)
        fun open(c: ByteArray) = String(incoming.open(c, NOTHING))
    }

    /** ChaCha20-Poly1305 with a counter: each message only once, and in order. */
    class Box(key: ByteArray) {
        private val key = SecretKeySpec(key, "ChaCha20")
        private var n = 0L
        fun seal(p: ByteArray, ad: ByteArray) = run(Cipher.ENCRYPT_MODE, p, ad)
        fun open(c: ByteArray, ad: ByteArray) = run(Cipher.DECRYPT_MODE, c, ad)
        private fun run(mode: Int, x: ByteArray, ad: ByteArray): ByteArray {
            val nonce = ByteArray(12)
            for (i in 0..7) nonce[4 + i] = (n ushr (8 * i)).toByte()
            val out = Cipher.getInstance("ChaCha20-Poly1305").run { init(mode, key, IvParameterSpec(nonce)); updateAAD(ad); doFinal(x) }
            n++
            return out
        }
    }

    companion object {
        private val NAME = "Noise_NNpsk0_25519_ChaChaPoly_SHA256".toByteArray()
        private val NOTHING = ByteArray(0)
        // what stands before the 32 bytes of an X25519 key in its usual (X.509) form
        private val HEAD = byteArrayOf(0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6e, 0x03, 0x21, 0x00)

        private fun sha256(vararg b: ByteArray): ByteArray = MessageDigest.getInstance("SHA-256").run { b.forEach(::update); digest() }

        private fun hkdf(ck: ByteArray, input: ByteArray): List<ByteArray> {
            fun hmac(key: ByteArray, vararg b: ByteArray) = Mac.getInstance("HmacSHA256").run { init(SecretKeySpec(key, "HmacSHA256")); b.forEach(::update); doFinal() }
            val temp = hmac(ck, input)
            val a = hmac(temp, byteArrayOf(1)); val b = hmac(temp, a, byteArrayOf(2))
            return listOf(a, b, hmac(temp, b, byteArrayOf(3)))
        }

        private fun agree(ours: KeyPair, theirs: ByteArray): ByteArray = KeyAgreement.getInstance("XDH").run {
            init(ours.private)
            doPhase(KeyFactory.getInstance("XDH").generatePublic(X509EncodedKeySpec(HEAD + theirs)), true)
            generateSecret()
        }
    }
}
