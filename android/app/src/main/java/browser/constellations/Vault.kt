package browser.constellations

import android.app.KeyguardManager
import android.content.ContentValues
import android.hardware.biometrics.BiometricManager.Authenticators
import android.hardware.biometrics.BiometricPrompt
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.security.keystore.UserNotAuthenticatedException
import android.util.Base64
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.spec.MGF1ParameterSpec
import java.security.spec.X509EncodedKeySpec
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.Mac
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.OAEPParameterSpec
import javax.crypto.spec.PSource
import javax.crypto.spec.SecretKeySpec

class Login(val id: Long, val origin: String, val name: String, val secret: String, val mark: String) { val site get() = Address.site(origin) }

/**
 * Saved passwords. Each is locked with a key of its own, and that with the public half of a key pair in Android's
 * Keystore. Its other half never leaves there and only works for a minute after your fingerprint, face or screen lock.
 * So a password can be saved at any time but read by nobody without you.
 */
class Vault(private val book: Book) {
    private val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
    private val oaep = OAEPParameterSpec("SHA-256", "MGF1", MGF1ParameterSpec.SHA1, PSource.PSpecified.DEFAULT)
    private fun b64(b: ByteArray) = Base64.encodeToString(b, Base64.NO_WRAP)
    private fun raw(s: String) = Base64.decode(s, Base64.NO_WRAP)

    /** Without a screen lock Android gives no such key. */
    fun possible(ui: MainActivity) = ui.getSystemService(KeyguardManager::class.java).isDeviceSecure

    /** Android ends the key for good when the screen lock is turned off, also if a new one is set later. */
    private fun alive() = store.containsAlias(PAIR) && try { Cipher.getInstance("RSA/ECB/OAEPPadding").init(Cipher.DECRYPT_MODE, store.getKey(PAIR, null), oaep); true } catch (e: UserNotAuthenticatedException) { true } catch (e: java.security.GeneralSecurityException) { false }

    @Synchronized private fun pair(): java.security.PublicKey {
        if (!alive()) KeyPairGenerator.getInstance("RSA", "AndroidKeyStore").apply {
            initialize(KeyGenParameterSpec.Builder(PAIR, KeyProperties.PURPOSE_DECRYPT).setKeySize(2048).setDigests(KeyProperties.DIGEST_SHA256, KeyProperties.DIGEST_SHA1)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_RSA_OAEP).setUserAuthenticationRequired(true)
                .setUserAuthenticationParameters(OPEN_FOR, KeyProperties.AUTH_BIOMETRIC_STRONG or KeyProperties.AUTH_DEVICE_CREDENTIAL).build())
        }.also {
            store.deleteEntry(PAIR)
            // What the old key locked is lost. Without its mark such a login is offered to be kept again.
            book.writableDatabase.update("login", ContentValues().apply { put("mark", "") }, null, null)
        }.generateKeyPair()
        // Taken out of the store, the public half works without asking you.
        return store.getCertificate(PAIR).publicKey.let { KeyFactory.getInstance("RSA").generatePublic(X509EncodedKeySpec(it.encoded)) }
    }

    private fun lock(password: String): String {
        val key = KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        val c = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, key) }
        val text = c.doFinal(password.toByteArray())
        val wrapped = Cipher.getInstance("RSA/ECB/OAEPPadding").apply { init(Cipher.ENCRYPT_MODE, pair(), oaep) }.doFinal(key.encoded)
        return listOf(wrapped, c.iv, text).joinToString(".", transform = ::b64)
    }

    /** The password itself; null when Android's key does not open it (any more). Only after `unlock`. */
    fun open(l: Login): String? = runCatching {
        val (wrapped, iv, text) = l.secret.split('.').map(::raw)
        val key = Cipher.getInstance("RSA/ECB/OAEPPadding").apply { init(Cipher.DECRYPT_MODE, store.getKey(PAIR, null), oaep) }.doFinal(wrapped)
        String(Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.DECRYPT_MODE, SecretKeySpec(key, "AES"), GCMParameterSpec(128, iv)) }.doFinal(text))
    }.onFailure { android.util.Log.w("Constellations", "a password did not open: ${it.javaClass.simpleName}") }.getOrNull()

    /** A mark by which the same login is known again without opening it. */
    private fun mark(origin: String, name: String, password: String): String {
        val key = store.getKey(MARK, null) as SecretKey? ?: KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_HMAC_SHA256, "AndroidKeyStore").apply { init(KeyGenParameterSpec.Builder(MARK, KeyProperties.PURPOSE_SIGN).build()) }.generateKey()
        return b64(Mac.getInstance("HmacSHA256").apply { init(key) }.doFinal("$origin\u0000$name\u0000$password".toByteArray()))
    }

    fun all(): List<Login> = book.readableDatabase.rawQuery("SELECT id, origin, name, secret, mark FROM login ORDER BY origin, name", null).use { c -> ArrayList<Login>().apply { while (c.moveToNext()) add(Login(c.getLong(0), c.getString(1), c.getString(2), c.getString(3), c.getString(4))) } }.sortedBy { it.site }
    /** Those of a site and of the sites below or above it. The engine takes out what does not fit the page. */
    fun of(domain: String) = domain.lowercase().let { d -> all().filter { val h = Address.host(it.origin); h == d || h.endsWith(".$d") || d.endsWith(".$h") } }

    fun knows(origin: String, name: String, password: String) = alive() && mark(origin, name, password).let { m -> all().any { it.mark == m } }
    /** Whether there is one that still opens. */
    fun has(origin: String, name: String) = alive() && find(origin, name)?.mark?.isNotEmpty() == true
    private fun find(origin: String, name: String) = all().find { it.origin == origin && it.name == name }

    fun save(origin: String, name: String, password: String) {
        val row = ContentValues().apply { put("origin", origin); put("name", name); put("secret", lock(password)); put("mark", mark(origin, name, password)); put("time", System.currentTimeMillis()) }
        val old = find(origin, name)
        if (old == null) book.writableDatabase.insertOrThrow("login", null, row) else book.writableDatabase.update("login", row, "id = ?", arrayOf("${old.id}"))
    }
    fun remove(l: Login) { book.writableDatabase.delete("login", "id = ?", arrayOf("${l.id}")) }

    /** Adds what is new in a passwords file. Not for the main thread. Null: not such a file. */
    fun bring(text: String): Int? {
        pair() // a new one first if the old key is gone, so that what it locked counts as missing here
        val have = all().filter { it.mark.isNotEmpty() }.map { it.origin to it.name }.toHashSet()
        var n = 0
        for (r in Checks.logins(text) ?: return null) { val o = origin(r.url) ?: continue; if (have.add(o to r.name)) { save(o, r.name, r.password); n++ } }
        return n
    }
    /** All of them in the layout of Chrome and Brave. Those lost with an old key are left out. After `unlock`, and not for the main thread. */
    fun file(): String = (if (alive()) all() else emptyList()).filter { it.mark.isNotEmpty() }.joinToString("", "name,url,username,password,note\r\n") { l -> "${Checks.cell(l.site)},${Checks.cell(l.origin)},${Checks.cell(l.name)},${Checks.cell(open(l) ?: throw java.io.IOException("locked"))},\r\n" }

    /** Android asks for your fingerprint, face or screen lock. */
    fun unlock(ui: MainActivity, why: String, then: (Boolean) -> Unit) {
        if (!possible(ui)) { ui.say("Set a screen lock in Android first"); then(false); return }
        var done = false
        fun end(yes: Boolean) { if (!done) { done = true; then(yes) } }
        BiometricPrompt.Builder(ui).setTitle(why).setAllowedAuthenticators(Authenticators.BIOMETRIC_STRONG or Authenticators.DEVICE_CREDENTIAL).build()
            .authenticate(android.os.CancellationSignal(), ui.mainExecutor, object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(r: BiometricPrompt.AuthenticationResult?) = end(true)
                override fun onAuthenticationError(code: Int, words: CharSequence?) = end(false)
            })
    }

    companion object {
        private const val PAIR = "passwords"
        private const val MARK = "marks"
        private const val OPEN_FOR = 60
        /** "https://example.com" of a longer address, or of a bare name; null when it is none. */
        fun origin(url: String): String? { val u = if ("://" in url) url else "https://$url"; val h = Address.host(u); return if (h.isEmpty() || h.any { it.isWhitespace() }) null else u.substringBefore("://").lowercase() + "://" + u.substringAfter("://").split('/', '?', '#').first().substringAfterLast('@').lowercase() }

        /** Keys for AI services: locked by a key in the Keystore that works without asking, as the browser uses them by itself. */
        private fun small(): SecretKey { val s = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }; return s.getKey("keys", null) as SecretKey? ?: KeyGenerator.getInstance("AES", "AndroidKeyStore").apply { init(KeyGenParameterSpec.Builder("keys", KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT).setBlockModes("GCM").setEncryptionPaddings("NoPadding").build()) }.generateKey() }
        fun keep(name: String, secret: String) { if (secret.isEmpty()) Prefs.note("key-$name", "") else { val c = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, small()) }; Prefs.note("key-$name", listOf(c.iv, c.doFinal(secret.toByteArray())).joinToString(".") { Base64.encodeToString(it, Base64.NO_WRAP) }) } }
        fun kept(name: String): String = runCatching { val (iv, text) = Prefs.note("key-$name").ifEmpty { return "" }.split('.').map { Base64.decode(it, Base64.NO_WRAP) }; String(Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.DECRYPT_MODE, small(), GCMParameterSpec(128, iv)) }.doFinal(text)) }.getOrDefault("")
    }
}
