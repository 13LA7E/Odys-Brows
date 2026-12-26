package browser.constellations

import android.annotation.SuppressLint
import android.content.Context
import android.os.Build
import android.provider.Settings
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import org.json.JSONArray
import org.json.JSONObject
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.IOException
import java.math.BigInteger
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.NetworkInterface
import java.net.Socket
import java.net.SocketTimeoutException
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.MessageDigest
import java.security.Principal
import java.security.PrivateKey
import java.security.SecureRandom
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import java.security.spec.ECGenParameterSpec
import java.util.Base64
import java.util.Date
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLSocket
import javax.net.ssl.X509ExtendedKeyManager
import javax.net.ssl.X509TrustManager
import javax.security.auth.x500.X500Principal

/**
 * The way to your computers (M-03, `docs/SYNC.md`; its other half is `app/sync`). The phone calls, the computer listens.
 * Each knows the other by the SHA-256 of its certificate, exchanged once through the code on the computer's screen.
 * Nothing here runs on the main thread.
 */
object Link {
    const val PROTOCOL = "cnst-sync/1"
    private const val ALIAS = "sync"
    private const val LARGEST = 8 shl 20

    /** What the code on the screen says. */
    class Code(val id: String, val secret: String, val port: Int, val at: List<String>)

    /** A computer that let this phone in. `find` lets the phone find it again; it opens nothing. */
    class Computer(val id: String, val name: String, val port: Int, val at: List<String>, val find: String, val seen: Long) {
        fun with(name: String = this.name, at: List<String> = this.at, seen: Long = this.seen) = Computer(id, name, port, at, find, seen)
    }
    class Refused(val why: String) : IOException(why)

    // --- The code ---

    private val CODE = Regex("CNST1\\|([\\w-]{43})\\|([\\w-]{22})\\|(\\d{1,5})\\|([\\d.,]{0,120})")
    fun read(text: String): Code? {
        val (id, secret, port, at) = (CODE.matchEntire(text) ?: return null).destructured
        val places = at.split(',').filter(::near)
        val p = port.toInt()
        return if (p !in 1..65535 || places.isEmpty()) null else Code(id, secret, p, places.take(6))
    }

    /** Addresses of a home network, and Tailscale's. A code must not send the phone anywhere else. */
    fun near(a: String): Boolean {
        val n = a.split('.').map { it.toIntOrNull()?.takeIf { v -> v in 0..255 && it == "$v" } ?: return false }
        if (n.size != 4) return false
        return n[0] == 10 || n[0] == 192 && n[1] == 168 || n[0] == 172 && n[1] in 16..31 || n[0] == 100 && n[1] in 64..127
    }

    // --- The computers that are known ---

    private const val KEPT = "computers"
    fun computers(): List<Computer> = runCatching {
        val l = JSONArray(Prefs.note(KEPT))
        (0 until l.length()).map { l.getJSONObject(it) }.map { Computer(it.getString("id"), it.getString("name"), it.getInt("port"), it.getJSONArray("at").texts(), it.getString("find"), it.optLong("seen")) }
    }.getOrDefault(emptyList())
    private fun keep(change: (List<Computer>) -> List<Computer>) = synchronized(this) {
        Prefs.note(KEPT, JSONArray(change(computers()).map { JSONObject().put("id", it.id).put("name", it.name).put("port", it.port).put("at", JSONArray(it.at)).put("find", it.find).put("seen", it.seen) }).toString())
    }
    private fun JSONArray.texts() = (0 until length()).map { optString(it) }.filter(::near).take(6)
    private fun line(s: String) = s.filter { it >= ' ' && it !in '\u200b'..'\u200f' && it !in '\u202a'..'\u202e' && it !in '\u2066'..'\u2069' }.trim().take(40).ifEmpty { "Computer" }

    // --- Who this phone is ---

    /** The key is made in Android's Keystore and never leaves it. */
    private fun own(): Pair<PrivateKey, X509Certificate> = synchronized(this) {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        if (!store.containsAlias(ALIAS)) KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, "AndroidKeyStore").apply {
            initialize(KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_SIGN)
                .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
                // TLS makes the digest itself and hands over only that.
                .setDigests(KeyProperties.DIGEST_NONE, KeyProperties.DIGEST_SHA256)
                // The name says nothing about whose it is.
                .setCertificateSubject(X500Principal("CN=device")).setCertificateSerialNumber(BigInteger.ONE)
                .setCertificateNotBefore(Date(1577836800000)).setCertificateNotAfter(Date(4070908800000)).build())
        }.generateKeyPair()
        Pair(store.getKey(ALIAS, null) as PrivateKey, store.getCertificate(ALIAS) as X509Certificate)
    }
    private fun b64(b: ByteArray) = Base64.getUrlEncoder().withoutPadding().encodeToString(b)
    fun fingerprint(certificate: ByteArray) = b64(MessageDigest.getInstance("SHA-256").digest(certificate))

    /** Takes one certificate and no other. No authority is asked, so none can be tricked. */
    @SuppressLint("CustomX509TrustManager")
    private class Only(val id: String) : X509TrustManager {
        override fun checkClientTrusted(chain: Array<X509Certificate>, how: String) = throw CertificateException("not a server")
        override fun checkServerTrusted(chain: Array<X509Certificate>, how: String) { if (chain.isEmpty() || fingerprint(chain[0].encoded) != id) throw CertificateException("another computer") }
        override fun getAcceptedIssuers() = emptyArray<X509Certificate>()
    }
    private class Mine(val key: PrivateKey, val certificate: X509Certificate) : X509ExtendedKeyManager() {
        override fun getClientAliases(type: String?, issuers: Array<Principal>?) = arrayOf(ALIAS)
        override fun chooseClientAlias(types: Array<String>?, issuers: Array<Principal>?, s: Socket?) = ALIAS
        override fun getServerAliases(type: String?, issuers: Array<Principal>?) = null
        override fun chooseServerAlias(type: String?, issuers: Array<Principal>?, s: Socket?) = null
        override fun getCertificateChain(alias: String?) = arrayOf(certificate)
        override fun getPrivateKey(alias: String?) = key
    }

    // --- The connection ---

    class Line(private val s: SSLSocket, val at: String) : AutoCloseable {
        private val from = DataInputStream(s.inputStream.buffered())
        private val to = DataOutputStream(s.outputStream.buffered())
        fun write(m: JSONObject) { val b = m.toString().toByteArray(); to.writeInt(b.size); to.write(b); to.flush() }
        fun read(wait: Int = 15_000): JSONObject {
            s.soTimeout = wait
            val n = from.readInt()
            if (n !in 2..LARGEST) throw IOException("too large")
            return JSONObject(String(ByteArray(n).also(from::readFully)))
        }
        fun ask(m: JSONObject): JSONObject { write(m); return read() }
        override fun close() { runCatching { s.close() } }
    }

    private fun open(id: String, at: String, port: Int): Line {
        val (key, certificate) = own()
        val tls = SSLContext.getInstance("TLSv1.3").apply { init(arrayOf(Mine(key, certificate)), arrayOf(Only(id)), null) }
        val plain = Socket()
        try {
            plain.connect(InetSocketAddress(InetAddress.getByName(at), port), 2500)
            plain.tcpNoDelay = true
            plain.soTimeout = 10_000
            val s = tls.socketFactory.createSocket(plain, at, port, true) as SSLSocket
            s.enabledProtocols = arrayOf("TLSv1.3")
            s.sslParameters = s.sslParameters.apply { applicationProtocols = arrayOf(PROTOCOL) }
            s.startHandshake()
            if (s.applicationProtocol != PROTOCOL) throw IOException("another version")
            return Line(s, at)
        } catch (e: Exception) { runCatching { plain.close() }; throw e }
    }
    private fun hello() = JSONObject().put("hello", 1).put("kind", "phone").put("name", name)
    private var name = Build.MODEL
    fun begin(c: Context) { name = Settings.Global.getString(c.contentResolver, Settings.Global.DEVICE_NAME)?.ifBlank { null } ?: Build.MODEL }

    /** Goes along the addresses of the code. `waiting`: the computer now asks its owner. */
    fun pair(c: Code, waiting: () -> Unit): Computer {
        var last: Exception = IOException("no address")
        for (at in c.at) {
            val line = try { open(c.id, at, c.port) } catch (e: Exception) { last = e; continue }
            line.use {
                var a = it.ask(hello().put("secret", c.secret))
                if (a.optBoolean("wait")) { waiting(); a = it.read(70_000) }
                if (!a.optBoolean("ok")) throw Refused(a.optString("no"))
                val new = Computer(c.id, line(a.optString("name")), c.port, (listOf(at) + (a.optJSONArray("at")?.texts() ?: emptyList())).distinct().take(6), a.optString("find"), System.currentTimeMillis())
                keep { l -> l.filter { o -> o.id != c.id } + new }
                return new
            }
        }
        throw last
    }

    /** Connects to a known computer: where it was last, where else it said it is, and if it is nowhere there it is looked for. */
    fun call(c: Computer): Line {
        for (at in c.at) runCatching { return greet(c, open(c.id, at, c.port)) }.onFailure { if (it is Refused) throw it }
        return greet(c, open(c.id, find(c) ?: throw IOException("not there"), c.port))
    }
    private fun greet(c: Computer, l: Line): Line {
        try {
            val a = l.ask(hello())
            if (!a.optBoolean("ok")) throw Refused(a.optString("no"))
            val at = (listOf(l.at) + (a.optJSONArray("at")?.texts() ?: emptyList())).distinct().take(6)
            keep { all -> all.map { if (it.id == c.id) it.with(line(a.optString("name")), at, System.currentTimeMillis()) else it } }
            return l
        } catch (e: Exception) { l.close(); throw e }
    }

    /** Forgets it here, and tells it if it is there. */
    fun leave(c: Computer) {
        runCatching { call(c).use { it.ask(JSONObject().put("do", "leave")) } }
        keep { l -> l.filter { it.id != c.id } }
    }

    // --- Finding it again ---

    private fun seal(key: ByteArray, what: String, rest: ByteArray) = Mac.getInstance("HmacSHA256").run { init(SecretKeySpec(key, "HmacSHA256")); update(what.toByteArray()); doFinal(rest) }
    /** The question to everyone in the network, and the only answer that counts. See `find.rs`. */
    fun question(find: String, seconds: Long, random: ByteArray): Pair<ByteArray, ByteArray> {
        val key = Base64.getUrlDecoder().decode(find)
        val head = java.nio.ByteBuffer.allocate(24).putLong(seconds).put(random).array()
        return Pair(head + seal(key, "ask", head), seal(key, "here", head))
    }
    fun find(c: Computer): String? = DatagramSocket().use { s ->
        s.broadcast = true
        val (ask, want) = question(c.find, System.currentTimeMillis() / 1000, ByteArray(16).also { SecureRandom().nextBytes(it) })
        val all = NetworkInterface.getNetworkInterfaces().toList().filter { it.isUp && !it.isLoopback }.flatMap { it.interfaceAddresses }.mapNotNull { it.broadcast }
        for (to in all) runCatching { s.send(DatagramPacket(ask, ask.size, to, c.port)) }
        val end = System.currentTimeMillis() + 2000
        var there: String? = null
        while (there == null) {
            val p = DatagramPacket(ByteArray(64), 64)
            s.soTimeout = (end - System.currentTimeMillis()).toInt().takeIf { it > 0 } ?: break
            try { s.receive(p) } catch (_: SocketTimeoutException) { break }
            val from = p.address.hostAddress ?: continue
            if (MessageDigest.isEqual(p.data.copyOf(p.length), want) && near(from)) there = from
        }
        there
    }
}
