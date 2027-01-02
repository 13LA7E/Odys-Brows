package browser.constellations

import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection

/**
 * Tools of other programs, over the Model Context Protocol, as on the computer (`app/ai/src/mcp.rs`): version 2026-07-28, which
 * has no handshake, and 2025-11-25 and older, which do. What a server says is untrusted: words of bounded length for the model,
 * never a reason to skip the question to you. A key goes to the address it was typed in for, and never along with a redirect.
 */
object Mcp {
    class Tool(val name: String, val about: String, val readsOnly: Boolean, val schema: JSONObject)
    class Server(val id: String, val name: String, val url: String, val on: Boolean = false, val tools: List<Tool> = emptyList(), val free: Set<String> = emptySet()) {
        /** Whether you have to be asked before this tool is used: always, unless it only reads and you said so. */
        fun asks(tool: String) = !(tool in free && tools.any { it.name == tool && it.readsOnly })
        fun with(name: String = this.name, url: String = this.url, on: Boolean = this.on, tools: List<Tool> = this.tools, free: Set<String> = this.free) = Server(id, name, url, on, tools, free)
        val key get() = "mcp-$id"
    }
    private const val NOW = "2026-07-28"
    private const val BEFORE = "2025-11-25"
    private const val MOST_TOOLS = 60
    private const val MOST_TEXT = 8_000
    private val NAME = Regex("[A-Za-z0-9_./-]{1,128}")

    fun all(): List<Server> = runCatching { JSONArray(Prefs.note("mcp").ifEmpty { "[]" }).let { l -> (0 until l.length()).map { i -> l.getJSONObject(i).let { o ->
        Server(o.getString("id"), o.getString("name"), o.getString("url"), o.optBoolean("on"), o.getJSONArray("tools").let { t -> (0 until t.length()).map { t.getJSONObject(it) }.map { x -> Tool(x.getString("name"), x.optString("about"), x.optBoolean("reads"), x.optJSONObject("schema") ?: JSONObject()) } },
            o.optJSONArray("free")?.let { f -> (0 until f.length()).map { f.getString(it) }.toSet() } ?: emptySet())
    } } } }.getOrDefault(emptyList())
    fun keep(l: List<Server>) = Prefs.note("mcp", JSONArray(l.map { s -> JSONObject().put("id", s.id).put("name", s.name).put("url", s.url).put("on", s.on).put("free", JSONArray(s.free.toList()))
        .put("tools", JSONArray(s.tools.map { JSONObject().put("name", it.name).put("about", it.about).put("reads", it.readsOnly).put("schema", it.schema) })) }).toString())
    fun put(s: Server) = keep(all().let { l -> if (l.any { it.id == s.id }) l.map { if (it.id == s.id) s else it } else l + s })
    fun remove(s: Server) { Vault.keep(s.key, ""); keep(all().filter { it.id != s.id }) }

    /** The address of a server as it may be used. Not for the main thread: a plain one is looked up. */
    fun address(typed: String): String {
        val t = typed.trim().substringBefore('#').let { if ("://" in it) it else "https://$it" }
        if (!Address.isWeb(t) || Address.host(t).isEmpty() || t.any { it <= ' ' }) throw Ai.Trouble("That address is not valid.")
        if ('@' in t.substringAfter("://").substringBefore('/')) throw Ai.Trouble("Put the key in its own field, not in the address.")
        if (!t.startsWith("https://", true) && !Ai.home(t)) throw Ai.Trouble("Servers out on the internet need an address with https://.")
        return t
    }

    /** Signs that show nothing, or turn what stands beside them around. */
    private fun unseen(c: Int) = Character.isISOControl(c) || c in setOf(0xad, 0x61c, 0x115f, 0x1160, 0x3164, 0xffa0, 0xfeff) || c in 0x180b..0x180f || c in 0x200b..0x200f || c in 0x202a..0x202e || c in 0x2060..0x206f || c in 0xfe00..0xfe0f || c in 0xe0000..0xe0fff
    private fun seen(s: String) = StringBuilder().also { o -> s.codePoints().forEach { c -> if (c == 10 || c == 9 || !unseen(c)) o.appendCodePoint(c) } }.toString()
    /** What a tool is given, so that the question shows all of it: nothing invisible, nothing too long to read. */
    fun tidy(args: JSONObject): JSONObject {
        fun clean(v: Any?): Any? = when (v) { is String -> seen(v); is JSONArray -> JSONArray((0 until v.length()).map { clean(v.get(it)) }); is JSONObject -> JSONObject().also { o -> for (k in v.keys()) o.put(seen(k), clean(v.get(k))) }; else -> v }
        val out = clean(args) as JSONObject
        if (out.keys().asSequence().any { it.length > 80 || out.get(it).toString().length > 4000 }) throw Ai.Trouble("a value is longer than 4000 characters, more than the user can check. Use less, or several steps")
        return out
    }
    /** One line, without signs that could make it look like something else. */
    fun plain(text: String, most: Int): String {
        val one = seen(text).split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" ")
        return if (one.length > most) one.take(most - 1) + "…" else one
    }
    /** A value as a header: as it is, or in the specification's wrapping. */
    fun header(v: String) = if (v.isNotEmpty() && v.trim() == v && v.all { it in ' '..'~' } && !v.startsWith("=?")) v else "=?base64?${java.util.Base64.getEncoder().encodeToString(v.toByteArray())}?="

    private fun JSONArray?.objects() = if (this == null) emptyList() else (0 until length()).mapNotNull { optJSONObject(it) }

    /** What the model needs of a tool's schema: names, kinds, a few words. */
    private fun small(schema: JSONObject?): JSONObject {
        val from = schema?.optJSONObject("properties") ?: JSONObject(); val to = JSONObject()
        for (k in from.keys().asSequence().filter { it.length <= 80 }.take(30)) from.optJSONObject(k)?.let { v ->
            val p = JSONObject()
            (v.opt("type") as? String)?.let { p.put("type", plain(it, 20)) }; (v.opt("description") as? String)?.let { p.put("description", plain(it, 120)) }
            v.optJSONArray("enum")?.let { e -> p.put("enum", JSONArray((0 until e.length()).mapNotNull { e.opt(it) as? String }.take(12).map { plain(it, 40) })) }
            (v.opt("x-mcp-header") as? String)?.let { p.put("x-mcp-header", it) }
            to.put(k, p)
        }
        val need = schema?.optJSONArray("required")?.let { r -> (0 until r.length()).map { r.optString(it) }.filter { to.has(it) } } ?: emptyList()
        return JSONObject().put("properties", to).put("required", JSONArray(need))
    }

    /** The tools in words for the model. */
    fun prompt(servers: List<Server>): String {
        val out = StringBuilder()
        for (s in servers) for (t in s.tools) {
            val p = t.schema.optJSONObject("properties") ?: JSONObject(); val need = t.schema.optJSONArray("required")?.toString() ?: ""
            val args = p.keys().asSequence().map { k -> val v = p.getJSONObject(k); "$k: ${v.optString("type", "any")}${v.optJSONArray("enum")?.let { " $it" } ?: ""}${v.optString("description").let { if (it.isEmpty()) "" else " ($it)" }}${if (JSONObject.quote(k) in need) ", needed" else ""}" }.joinToString("; ")
            val line = "- server \"${s.name}\", name \"${t.name}\": ${t.about} Arguments: ${args.ifEmpty { "none" }}\n"
            if (out.length + line.length > 12_000) return out.append("- (more tools did not fit)\n").toString()
            out.append(line)
        }
        return out.toString()
    }

    /** What you are asked before a tool is used: which one, where, and everything it is given. */
    fun question(s: Server, tool: String, args: JSONObject) = "The assistant wants to use “$tool” of ${plain(s.name, 60)}. Allow it?" + args.keys().asSequence().joinToString("") { "\n${plain(it, 80)}: ${plain(args.get(it).toString(), 4000)}" }

    private class Older(words: String) : Exception(words)
    private class Version(val all: List<String>) : Exception()

    /** A conversation with one server. Not for the main thread. */
    class Talk(private val s: Server, private val run: Ai.Run) {
        private val url = address(s.url)
        private val host = Address.host(url)
        private val key = Vault.kept(s.key)
        private var old: Boolean? = null
        private var session: String? = null
        private var version = NOW
        private var next = 0

        /** The tools there are, as far as their names can be used. */
        fun tools(): List<Tool> {
            val out = ArrayList<Tool>(); var cursor = ""
            repeat(10) {
                val r = ask("tools/list", JSONObject().apply { if (cursor.isNotEmpty()) put("cursor", cursor) }, emptyMap(), 20)
                for (t in r.optJSONArray("tools").objects()) {
                    val n = t.optString("name"); val hints = t.optJSONObject("annotations")
                    if (!NAME.matches(n) || out.any { it.name == n }) continue
                    out += Tool(n, plain(t.optString("description"), 300), hints?.opt("readOnlyHint") == true && hints.opt("destructiveHint") != true, small(t.optJSONObject("inputSchema")))
                    if (out.size == MOST_TOOLS) return out
                }
                val n = if (r.isNull("nextCursor")) "" else r.optString("nextCursor")
                if (n.isEmpty() || n == cursor) return out
                cursor = n
            }
            return out
        }

        /** Uses a tool; text for the model. It is sent once: after a broken connection nobody knows whether it was done. */
        fun call(t: Tool, args: JSONObject): String {
            // How it talks is found out with a question that does nothing, never with the tool itself.
            if (old == null) ask("tools/list", JSONObject(), emptyMap(), 20)
            val heads = HashMap<String, String>().apply { put("Mcp-Name", t.name) }
            t.schema.optJSONObject("properties")?.let { p -> for (k in p.keys()) { val h = p.optJSONObject(k)?.optString("x-mcp-header") ?: ""; if (NAME.matches(h) && '/' !in h && '.' !in h && args.has(k)) heads["Mcp-Param-$h"] = header(args.get(k).toString()) } }
            val r = ask("tools/call", JSONObject().put("name", t.name).put("arguments", args), heads, 120)
            if (r.optString("resultType") == "input_required") throw Ai.Trouble("it asks something in return, which this browser can’t answer")
            var text = r.optJSONArray("content").objects().joinToString("\n") { c -> when (val kind = c.optString("type")) {
                "text" -> c.optString("text"); "resource" -> c.optJSONObject("resource")?.optString("text")?.ifEmpty { null } ?: "(a file)"
                "resource_link" -> "${c.optString("name", "link")} (${c.optString("uri")})"; else -> "($kind: not shown)"
            } }.trim()
            if (text.isEmpty()) text = r.optJSONObject("structuredContent")?.toString() ?: ""
            if (text.length > MOST_TEXT) text = text.take(MOST_TEXT) + "\n(The rest was left out.)"
            if (r.opt("isError") == true) throw Ai.Trouble(text.ifEmpty { "it failed" })
            return text.ifEmpty { "Done." }
        }

        /** Ends what a server of the older kind keeps for us. */
        fun close() { val id = session ?: return; runCatching { Net.open(url, heads() + mapOf("Mcp-Session-Id" to id, "MCP-Protocol-Version" to version), wait = 3000).apply { requestMethod = "DELETE"; responseCode; disconnect() } } }

        private fun heads() = if (key.isEmpty()) emptyMap() else mapOf("Authorization" to "Bearer $key")

        private fun ask(method: String, params: JSONObject, heads: Map<String, String>, secs: Int): JSONObject {
            repeat(3) {
                if (old == true && session == null && version == NOW) greet()
                try { return send(method, JSONObject(params.toString()), heads, secs)!!.also { if (old == null) old = false } }
                // Only while finding out: a tool is never sent twice.
                catch (e: Older) { if (old == null) old = true else throw Ai.Trouble(e.message!!) }
                catch (e: Version) { if (old != null) throw Ai.Trouble("$host speaks another version of the protocol."); e.all.find { it > BEFORE && it != version && NAME.matches(it) }?.let { version = it } ?: run { old = true } }
            }
            throw Ai.Trouble("$host speaks another version of the protocol.")
        }
        private fun greet() {
            version = BEFORE
            try {
                val r = send("initialize", JSONObject().put("protocolVersion", BEFORE).put("capabilities", JSONObject()).put("clientInfo", me()), emptyMap(), 20)!!
                r.optString("protocolVersion").takeIf { NAME.matches(it) }?.let { version = it }
                send("notifications/initialized", null, emptyMap(), 20)
            } catch (e: Older) { throw Ai.Trouble(e.message!!) } catch (e: Version) { throw Ai.Trouble("$host speaks another version of the protocol.") }
        }
        private fun me() = JSONObject().put("name", "Constellations").put("version", BuildConfig.VERSION_NAME)

        private fun send(method: String, params: JSONObject?, more: Map<String, String>, secs: Int): JSONObject? {
            val old = old == true; val told = method.startsWith("notifications/"); val id = ++next
            val body = JSONObject().put("jsonrpc", "2.0").put("method", method); if (!told) body.put("id", id)
            if (!old) params?.put("_meta", JSONObject().put("io.modelcontextprotocol/protocolVersion", version).put("io.modelcontextprotocol/clientInfo", me()).put("io.modelcontextprotocol/clientCapabilities", JSONObject()))
            params?.let { body.put("params", it) }
            val heads = HashMap(heads()); heads["Content-Type"] = "application/json"; heads["Accept"] = "application/json, text/event-stream"
            if (method != "initialize") heads["MCP-Protocol-Version"] = version
            if (!old) { heads["Mcp-Method"] = method; heads.putAll(more) }
            session?.let { heads["Mcp-Session-Id"] = it }
            if (run.stopped) throw Ai.Trouble("Stopped")
            val c: HttpURLConnection; val code: Int
            try { c = Net.open(url, heads, body.toString().toByteArray(), secs * 1000); run.at = c; code = c.responseCode }
            catch (e: java.net.SocketTimeoutException) { throw Ai.Trouble("$host did not answer in time.") } catch (e: java.io.IOException) { throw Ai.Trouble("$host can’t be reached.") }
            try {
                when (code) {
                    401 -> throw Ai.Trouble(if (key.isEmpty()) "$host wants a key. Signing in through a web page isn’t supported." else "$host refused the key.")
                    403 -> throw Ai.Trouble("$host doesn’t allow this (403).")
                    in 300..399 -> throw Ai.Trouble("$host sends on to another address. Use that one if you know it: ${plain(c.getHeaderField("Location") ?: "not said", 120)}")
                    429, in 500..599 -> throw Ai.Trouble("$host answered $code.")
                }
                if (method == "initialize") session = c.getHeaderField("Mcp-Session-Id")?.takeIf { it.length < 1000 }
                if (told) return null
                val a = read(if (code < 400) c.inputStream else c.errorStream, id, "event-stream" in (c.contentType ?: "").lowercase()) ?: throw Older("$host is not an MCP server ($code).")
                val e = a.optJSONObject("error") ?: return a.optJSONObject("result") ?: throw Older("$host is not an MCP server ($code).")
                if (e.optInt("code") == -32022) throw Version(e.optJSONObject("data")?.optJSONArray("supported")?.let { l -> (0 until l.length()).map { l.optString(it) } } ?: emptyList())
                throw Older("$host: ${plain(e.optString("message", "an error"), 300)}")
            } catch (e: Ai.Trouble) { throw e } catch (e: java.io.IOException) { throw Ai.Trouble("$host: the connection broke off; it may have been done all the same") } finally { c.disconnect() }
        }
        /** The answer with this id, from a plain body or from a stream of events, which may stay open after it. */
        private fun read(from: java.io.InputStream?, id: Int, events: Boolean): JSONObject? {
            if (from == null) return null
            if (!events) return runCatching { JSONObject(String(from.readNBytesUpTo(4_000_000))) }.getOrNull()
            val data = StringBuilder(); var sum = 0
            from.bufferedReader().use { r -> while (true) {
                val l = r.readLine() ?: break
                sum += l.length; if (sum > 4_000_000) throw Ai.Trouble("$host: the answer is too large")
                if (l.startsWith("data:")) data.append(l.substring(5).trim()).append('\n')
                else if (l.isEmpty() && data.isNotEmpty()) { runCatching { JSONObject(data.toString()) }.getOrNull()?.let { if (it.opt("id") == id || it.isNull("id") && it.has("error")) return it }; data.clear() }
            } }
            return runCatching { JSONObject(data.toString()) }.getOrNull()?.takeIf { it.opt("id") == id }
        }
    }
}

/** Settings of one server; `id` empty: a new one. */
fun MainActivity.serverPage(id: String = ""): Unit = sheets.open("Tools") {
    val s = Mcp.all().find { it.id == id } ?: Mcp.Server(Notes.newId(), "", "")
    val known = Mcp.all().any { it.id == s.id }
    var name = s.name; var url = s.url; var key = ""
    val has = Vault.kept(s.key).isNotEmpty()
    words("A server that speaks the Model Context Protocol (MCP). You are asked before each use and see what is sent. Only add servers you trust: they get what the assistant sends them.")
    field("Name", "Notes", name) { name = it }
    field("Address", "https://example.com/mcp", url) { url = it }
    field("Key", if (has) "Saved. Type to replace it" else "If the server wants one", "", secret = true) { key = it }
    button(if (known) "Save and test" else "Add and test", true) {
        hideKeyboard()
        if (url.isBlank()) return@button say("The address is missing")
        say("Asking for its tools")
        val called = Mcp.plain(name, 40).ifEmpty { Address.host(url).ifEmpty { "Server" } }.let { n -> var x = n; var i = 2; while (Mcp.all().any { it.id != s.id && it.name == x }) x = "$n ${i++}"; x }
        val same = Address.origin(url.trim()) == Address.origin(s.url) && url.trim() == s.url
        // First the address, switched off, then the key: it never stands beside another server's address, and what was allowed there is not allowed here.
        if (!Address.isWeb(if ("://" in url) url.trim() else "https://${url.trim()}")) return@button cards.question("No connection", "That address is not valid.", buttons = listOf("OK" to {}))
        Mcp.put(Mcp.Server(s.id, called, url.trim(), false, if (same) s.tools else emptyList(), if (same) s.free else emptySet()))
        if (key.isNotBlank()) Vault.keep(s.key, key.trim()) else if (has && Address.origin(url.trim()) != Address.origin(s.url)) Vault.keep(s.key, "")
        Net.aside({ val t = Mcp.Server(s.id, called, Mcp.address(url), true); val talk = Mcp.Talk(t, Ai.Run()); t.with(tools = try { talk.tools() } finally { talk.close() }) }) { r ->
            val good = r.getOrNull()
            // Only a tool that is exactly as it was when you allowed it stays allowed.
            if (good != null && Mcp.all().any { it.id == s.id }) Mcp.put(good.with(free = if (same) good.tools.filter { n -> n.readsOnly && n.name in s.free && s.tools.any { it.name == n.name && it.readsOnly && it.about == n.about && it.schema.toString() == n.schema.toString() } }.map { it.name }.toSet() else emptySet()))
            if (sheets.top == "Tools") { sheets.back(); if (Mcp.all().any { it.id == s.id }) serverPage(s.id) }
            val n = good?.tools?.size ?: 0
            if (good != null) say("It works: $n ${if (n == 1) "tool" else "tools"}") else cards.question("No connection", (r.exceptionOrNull() as? Ai.Trouble)?.message ?: "Something went wrong.", buttons = listOf("OK" to {}))
        }
    }
    if (!known) return@open
    switch("Use this server", "", s.on) { on -> Mcp.all().find { it.id == s.id }?.let { Mcp.put(it.with(on = on)) } }
    if (has) button("Forget the key") { Vault.keep(s.key, ""); sheets.refresh() }
    if (s.tools.isNotEmpty()) group("Its tools")
    for (t in s.tools) if (t.readsOnly) switch(t.name, listOf(t.about, "Ask each time.").filter { it.isNotEmpty() }.joinToString(" "), t.name !in s.free) { on -> Mcp.all().find { it.id == s.id }?.let { Mcp.put(it.with(free = if (on) it.free - t.name else it.free + t.name)) } }
        else row(t.name, listOf(t.about, "May change something: always asks.").filter { it.isNotEmpty() }.joinToString(" "))
    group("Remove")
    button("Remove this server") { cards.question("Remove ${s.name}?", "Its key is deleted too.", buttons = listOf("Cancel" to {}, "Remove" to { Mcp.remove(s); sheets.back() })) }
}
