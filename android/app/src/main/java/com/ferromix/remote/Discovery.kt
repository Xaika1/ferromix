package com.ferromix.remote

import android.content.Context
import android.net.ConnectivityManager
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.Inet4Address
import java.net.InetAddress
import java.net.SocketTimeoutException
import java.util.concurrent.ConcurrentHashMap

object Discovery {
    const val UDP_PORT = 53588
    private val PORTS = listOf(8088, 8089, 8090)

    private data class Net(val address: Inet4Address, val prefix: Int)

    private fun localNet(context: Context): Net? {
        val cm = context.getSystemService(ConnectivityManager::class.java) ?: return null
        val lp = cm.getLinkProperties(cm.activeNetwork) ?: return null
        return lp.linkAddresses
            .firstOrNull { it.address is Inet4Address && !it.address.isLoopbackAddress }
            ?.let { Net(it.address as Inet4Address, it.prefixLength) }
    }

    private fun broadcastOf(net: Net): InetAddress {
        val ip = net.address.address
        val bits = 32 - net.prefix.coerceIn(0, 32)
        var v = ((ip[0].toInt() and 0xff) shl 24) or ((ip[1].toInt() and 0xff) shl 16) or
            ((ip[2].toInt() and 0xff) shl 8) or (ip[3].toInt() and 0xff)
        if (bits > 0) v = v or ((1L shl bits) - 1).toInt()
        return InetAddress.getByAddress(
            byteArrayOf((v ushr 24).toByte(), (v ushr 16).toByte(), (v ushr 8).toByte(), v.toByte())
        )
    }

    suspend fun find(context: Context, timeoutMs: Long = 2500): List<Server> = withContext(Dispatchers.IO) {
        val found = ConcurrentHashMap<String, Server>()
        val net = localNet(context)
        coroutineScope {
            launch { udp(net, found, timeoutMs) }
            if (net != null) launch { sweep(net, found) }
        }
        found.values.sortedBy { it.name.lowercase() }
    }

    private fun udp(net: Net?, found: MutableMap<String, Server>, timeoutMs: Long) {
        runCatching {
            DatagramSocket().use { s ->
                s.broadcast = true
                s.soTimeout = 300
                val msg = "FERROMIX_DISCOVER".toByteArray()
                val targets = mutableListOf(InetAddress.getByName("255.255.255.255"))
                if (net != null) targets.add(broadcastOf(net))
                repeat(2) {
                    for (t in targets) runCatching { s.send(DatagramPacket(msg, msg.size, t, UDP_PORT)) }
                }
                val buf = ByteArray(4096)
                val end = System.currentTimeMillis() + timeoutMs
                while (System.currentTimeMillis() < end) {
                    val p = DatagramPacket(buf, buf.size)
                    try {
                        s.receive(p)
                    } catch (_: SocketTimeoutException) {
                        continue
                    }
                    val host = p.address.hostAddress ?: continue
                    val json = runCatching { JSONObject(String(p.data, 0, p.length)) }.getOrNull() ?: continue
                    Api.serverFrom(json, host)?.let { found["$host:${it.port}"] = it }
                }
            }
        }
    }

    private suspend fun sweep(net: Net, found: MutableMap<String, Server>) = coroutineScope {
        val own = net.address.address
        val gate = Semaphore(48)
        (1..254).filter { it != (own[3].toInt() and 0xff) }.map { last ->
            async(Dispatchers.IO) {
                gate.withPermit {
                    val host = "${own[0].toInt() and 0xff}.${own[1].toInt() and 0xff}.${own[2].toInt() and 0xff}.$last"
                    for (port in PORTS) {
                        val info = runCatching { Api(host, port, "").info(timeout = 500) }.getOrNull() ?: continue
                        Api.serverFrom(info, host)?.let { found["$host:${it.port}"] = it }
                        break
                    }
                }
            }
        }.awaitAll()
    }
}
