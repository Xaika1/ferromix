package com.ferromix.remote

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.text.InputType
import android.view.LayoutInflater
import android.view.View
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import androidx.lifecycle.lifecycleScope
import com.ferromix.remote.databinding.ActivityConnectBinding
import com.google.android.material.card.MaterialCardView
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

class ConnectActivity : AppCompatActivity() {
    private lateinit var b: ActivityConnectBinding
    private lateinit var prefs: Prefs
    private var searchJob: Job? = null
    private var connecting = false

    private val scan = registerForActivityResult(ScanContract()) { r ->
        r.contents?.let { handleQr(it) }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        b = ActivityConnectBinding.inflate(layoutInflater)
        setContentView(b.root)
        prefs = Prefs(this)
        b.host.setText(prefs.host)
        b.port.setText(prefs.port.toString())
        b.pin.setText(prefs.pin)
        b.scanQr.setOnClickListener {
            scan.launch(
                ScanOptions()
                    .setDesiredBarcodeFormats(ScanOptions.QR_CODE)
                    .setPrompt(getString(R.string.scan_prompt))
                    .setBeepEnabled(false)
                    .setOrientationLocked(false)
            )
        }
        b.search.setOnClickListener { search() }
        b.connect.setOnClickListener {
            val host = b.host.text.toString().trim()
            val port = b.port.text.toString().trim().toIntOrNull() ?: 8088
            if (host.isEmpty()) {
                b.status.text = getString(R.string.enter_host)
                return@setOnClickListener
            }
            connect(host, port, b.pin.text.toString().trim(), null)
        }
        intent?.data?.let { handleQr(it.toString()) }
        search()
        Updater.check(this, false)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        intent.data?.let { handleQr(it.toString()) }
    }

    private fun handleQr(text: String) {
        val uri = runCatching { Uri.parse(text.trim()) }.getOrNull()
        val host = uri?.getQueryParameter("host") ?: uri?.host
        if (uri == null || host.isNullOrEmpty()) {
            b.status.text = getString(R.string.qr_invalid)
            return
        }
        val port = uri.getQueryParameter("port")?.toIntOrNull() ?: uri.port.takeIf { it > 0 } ?: 8088
        val pin = uri.getQueryParameter("pin") ?: ""
        b.host.setText(host)
        b.port.setText(port.toString())
        b.pin.setText(pin)
        connect(host, port, pin, null)
    }

    private fun search() {
        searchJob?.cancel()
        b.searching.visibility = View.VISIBLE
        b.search.isEnabled = false
        b.servers.removeAllViews()
        searchJob = lifecycleScope.launch {
            val list = runCatching { Discovery.find(this@ConnectActivity) }.getOrDefault(emptyList())
            b.searching.visibility = View.GONE
            b.search.isEnabled = true
            b.servers.removeAllViews()
            if (list.isEmpty()) {
                b.servers.addView(TextView(this@ConnectActivity).apply {
                    text = getString(R.string.nothing_found)
                    setPadding(8, 8, 8, 8)
                })
            }
            for (s in list) addServerCard(s)
        }
    }

    private fun addServerCard(s: Server) {
        val card = LayoutInflater.from(this).inflate(R.layout.item_server, b.servers, false) as MaterialCardView
        card.findViewById<TextView>(R.id.serverName).text = s.name
        card.findViewById<TextView>(R.id.serverAddr).text = getString(R.string.server_addr, s.host, s.port, s.version)
        card.setOnClickListener {
            val pin = if (s.host == prefs.host && s.port == prefs.port) prefs.pin else b.pin.text.toString().trim()
            connect(s.host, s.port, pin, s.name)
        }
        b.servers.addView(card)
    }

    private fun connect(host: String, port: Int, pin: String, name: String?) {
        if (connecting) return
        connecting = true
        b.status.text = getString(R.string.connecting, host, port)
        lifecycleScope.launch {
            val api = Api(host, port, pin)
            try {
                val info = api.info()
                api.state()
                val serverName = name ?: info.optString("name", host)
                prefs.host = host
                prefs.port = port
                prefs.pin = pin
                prefs.name = serverName
                b.status.text = ""
                startActivity(
                    Intent(this@ConnectActivity, MainActivity::class.java)
                        .putExtra("host", host)
                        .putExtra("port", port)
                        .putExtra("pin", pin)
                        .putExtra("name", serverName)
                )
            } catch (_: UnauthorizedException) {
                b.status.text = ""
                askPin(host, port, name, pin.isNotEmpty())
            } catch (e: Exception) {
                b.status.text = getString(R.string.connect_failed, e.message ?: e.javaClass.simpleName)
            } finally {
                connecting = false
            }
        }
    }

    private fun askPin(host: String, port: Int, name: String?, wrong: Boolean) {
        val input = EditText(this).apply {
            inputType = InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_VARIATION_PASSWORD
            hint = "PIN"
        }
        val box = FrameLayout(this).apply {
            val pad = (20 * resources.displayMetrics.density).toInt()
            setPadding(pad, pad / 2, pad, 0)
            addView(input)
        }
        MaterialAlertDialogBuilder(this)
            .setTitle(if (wrong) R.string.pin_wrong else R.string.pin_title)
            .setMessage(R.string.pin_message)
            .setView(box)
            .setPositiveButton(R.string.connect) { _, _ ->
                val pin = input.text.toString().trim()
                b.pin.setText(pin)
                connect(host, port, pin, name)
            }
            .setNegativeButton(R.string.cancel, null)
            .show()
    }
}
