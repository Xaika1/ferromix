package com.ferromix.remote

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder

class UnauthorizedException : IOException("PIN")

data class Server(val name: String, val host: String, val port: Int, val needsPin: Boolean, val version: String)

class Api(val host: String, val port: Int, var pin: String) {

    private fun open(path: String, timeout: Int): HttpURLConnection {
        val c = URL("http://$host:$port$path").openConnection() as HttpURLConnection
        c.connectTimeout = timeout
        c.readTimeout = timeout
        c.useCaches = false
        if (pin.isNotEmpty()) c.setRequestProperty("X-FerroMix-Pin", pin)
        return c
    }

    suspend fun bytes(path: String, timeout: Int = 3000): ByteArray = withContext(Dispatchers.IO) {
        val c = open(path, timeout)
        try {
            val code = c.responseCode
            if (code == 401) throw UnauthorizedException()
            if (code !in 200..299) {
                val msg = c.errorStream?.use { it.readBytes().decodeToString() } ?: "HTTP $code"
                throw IOException(msg)
            }
            c.inputStream.use { it.readBytes() }
        } finally {
            c.disconnect()
        }
    }

    suspend fun text(path: String, timeout: Int = 3000) = bytes(path, timeout).decodeToString()

    suspend fun info(timeout: Int = 3000) = JSONObject(text("/api/info", timeout))

    suspend fun state() = JSONObject(text("/api/json"))

    suspend fun frame(src: String, width: Int) = bytes("/api/frame?src=$src&w=$width&q=65")

    suspend fun thumb(number: Int, width: Int = 256) = bytes("/api/thumb?input=$number&w=$width&q=60")

    suspend fun call(function: String, vararg params: Pair<String, Any>): String {
        val q = StringBuilder("/api/?Function=").append(enc(function))
        for ((k, v) in params) q.append('&').append(enc(k)).append('=').append(enc(v.toString()))
        return text(q.toString())
    }

    private fun enc(s: String) = URLEncoder.encode(s, "UTF-8")

    companion object {
        fun serverFrom(info: JSONObject, host: String): Server? {
            if (info.optString("app") != "FerroMix") return null
            return Server(
                name = info.optString("name", host),
                host = host,
                port = info.optInt("port", 8088),
                needsPin = info.optBoolean("pin", false),
                version = info.optString("version", ""),
            )
        }
    }
}
