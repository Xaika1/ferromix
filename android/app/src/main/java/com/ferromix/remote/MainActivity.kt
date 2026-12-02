package com.ferromix.remote

import android.annotation.SuppressLint
import android.content.res.ColorStateList
import android.graphics.BitmapFactory
import android.os.Bundle
import android.view.HapticFeedbackConstants
import android.view.KeyEvent
import android.view.LayoutInflater
import android.view.View
import android.view.WindowManager
import android.widget.GridLayout
import android.widget.ImageView
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.app.AppCompatActivity
import androidx.appcompat.widget.PopupMenu
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import com.ferromix.remote.databinding.ActivityMainBinding
import com.google.android.material.button.MaterialButton
import com.google.android.material.card.MaterialCardView
import com.google.android.material.chip.Chip
import com.google.android.material.slider.Slider
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

class MainActivity : AppCompatActivity() {
    private lateinit var b: ActivityMainBinding
    private lateinit var api: Api
    private lateinit var prefs: Prefs
    private var serverName = ""
    private var page = R.id.tabMixer
    private var state: JSONObject? = null
    private var inputs: List<JSONObject> = emptyList()
    private var gridKeys: List<Int> = emptyList()
    private val tiles = mutableMapOf<Int, MaterialCardView>()
    private var presKey: Int? = null
    private var presKeys: List<Int> = emptyList()
    private var audioKeys: List<Int> = emptyList()
    private val audioRows = mutableMapOf<Int, View>()
    private val dragging = mutableSetOf<Int>()
    private val lastSent = mutableMapOf<Int, Long>()
    private var tbarDragging = false
    private var connected = true

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        b = ActivityMainBinding.inflate(layoutInflater)
        setContentView(b.root)
        prefs = Prefs(this)
        api = Api(
            intent.getStringExtra("host") ?: prefs.host,
            intent.getIntExtra("port", prefs.port),
            intent.getStringExtra("pin") ?: prefs.pin,
        )
        serverName = intent.getStringExtra("name") ?: prefs.name
        b.toolbar.title = serverName
        b.toolbar.subtitle = "${api.host}:${api.port}"
        b.toolbar.menu.findItem(R.id.autoUpdate)?.isChecked = prefs.autoUpdate
        b.toolbar.setOnMenuItemClickListener {
            when (it.itemId) {
                R.id.disconnect -> finish()
                R.id.checkUpdate -> Updater.check(this, true)
                R.id.autoUpdate -> {
                    prefs.autoUpdate = !prefs.autoUpdate
                    it.isChecked = prefs.autoUpdate
                }
            }
            true
        }
        b.nav.setOnItemSelectedListener {
            showPage(it.itemId)
            true
        }
        setupMixer()
        setupPresentation()
        setupOutput()
        applyKeepScreen()
        showPage(R.id.tabMixer)
        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.STARTED) {
                launch { pollState() }
                launch { pollFrames() }
                launch { pollThumbs() }
            }
        }
    }

    private fun showPage(id: Int) {
        page = id
        b.pageMixer.visibility = if (id == R.id.tabMixer) View.VISIBLE else View.GONE
        b.pagePresentation.visibility = if (id == R.id.tabPresentation) View.VISIBLE else View.GONE
        b.pageAudio.visibility = if (id == R.id.tabAudio) View.VISIBLE else View.GONE
        b.pageOutput.visibility = if (id == R.id.tabOutput) View.VISIBLE else View.GONE
    }

    private fun send(function: String, vararg params: Pair<String, Any>) {
        lifecycleScope.launch {
            try {
                api.call(function, *params)
                refreshSoon()
            } catch (_: UnauthorizedException) {
                pinLost()
            } catch (e: Exception) {
                Toast.makeText(this@MainActivity, e.message ?: getString(R.string.no_connection), Toast.LENGTH_SHORT).show()
            }
        }
    }

    private fun tap(v: View, function: String, vararg params: Pair<String, Any>) {
        v.performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY)
        send(function, *params)
    }

    private var refreshRequested = false

    private fun refreshSoon() {
        refreshRequested = true
    }

    private fun pinLost() {
        Toast.makeText(this, R.string.pin_wrong, Toast.LENGTH_LONG).show()
        finish()
    }

    private suspend fun pollState() {
        while (lifecycleScope.isActive) {
            try {
                val s = api.state()
                state = s
                if (!connected) {
                    connected = true
                    b.toolbar.subtitle = "${api.host}:${api.port}"
                }
                render(s)
            } catch (_: UnauthorizedException) {
                pinLost()
                return
            } catch (_: Exception) {
                connected = false
                b.toolbar.subtitle = getString(R.string.no_connection)
            }
            var waited = 0
            while (waited < 700 && !refreshRequested) {
                delay(50)
                waited += 50
            }
            refreshRequested = false
        }
    }

    private suspend fun pollFrames() {
        while (lifecycleScope.isActive) {
            if (connected) {
                try {
                    when (page) {
                        R.id.tabMixer -> {
                            val w = (b.programImage.width.takeIf { it > 0 } ?: 360).coerceAtMost(640)
                            setImage(b.previewImage, runCatching { api.frame("preview", w) }.getOrNull())
                            setImage(b.programImage, runCatching { api.frame("program", w) }.getOrNull())
                        }
                        R.id.tabPresentation -> {
                            val key = presKey
                            val inp = inputs.firstOrNull { it.optInt("key") == key }
                            val w = (b.presImage.width.takeIf { it > 0 } ?: 720).coerceAtMost(1280)
                            val bytes = when {
                                inp == null -> null
                                inp.optBoolean("active") -> runCatching { api.frame("program", w) }.getOrNull()
                                inp.optBoolean("preview") -> runCatching { api.frame("preview", w) }.getOrNull()
                                else -> runCatching { api.thumb(inp.optInt("number"), 640) }.getOrNull()
                            }
                            setImage(b.presImage, bytes)
                        }
                    }
                } catch (_: Exception) {
                }
            }
            delay(450)
        }
    }

    private suspend fun pollThumbs() {
        while (lifecycleScope.isActive) {
            if (connected && page == R.id.tabMixer) {
                for (inp in inputs) {
                    val tile = tiles[inp.optInt("key")] ?: continue
                    val bytes = runCatching { api.thumb(inp.optInt("number")) }.getOrNull()
                    setImage(tile.findViewById(R.id.thumb), bytes)
                }
            }
            delay(2000)
        }
    }

    private fun setImage(view: ImageView, bytes: ByteArray?) {
        if (bytes == null) return
        val bmp = BitmapFactory.decodeByteArray(bytes, 0, bytes.size) ?: return
        view.setImageBitmap(bmp)
    }

    private fun render(s: JSONObject) {
        val arr: JSONArray = s.optJSONArray("inputs") ?: JSONArray()
        inputs = (0 until arr.length()).map { arr.getJSONObject(it) }
        renderMixer(s)
        renderPresentation()
        renderAudio(s)
        renderOutput(s)
    }

    private fun nameOf(flag: String): String {
        val i = inputs.firstOrNull { it.optBoolean(flag) } ?: return "—"
        return "${i.optInt("number")}  ${i.optString("title")}"
    }

    private fun setupMixer() {
        b.cut.setOnClickListener { tap(it, "Cut") }
        b.quickPlay.setOnClickListener { v ->
            inputs.firstOrNull { it.optBoolean("preview") }?.let { tap(v, "QuickPlay", "Input" to it.optInt("number")) }
        }
        b.ftb.setOnClickListener { tap(it, "FadeToBlack") }
        b.tbar.addOnSliderTouchListener(object : Slider.OnSliderTouchListener {
            override fun onStartTrackingTouch(slider: Slider) {
                tbarDragging = true
            }

            override fun onStopTrackingTouch(slider: Slider) {
                tbarDragging = false
                send("SetFader", "Value" to slider.value.toInt())
                if (slider.value >= 255f) slider.value = 0f
            }
        })
        b.tbar.addOnChangeListener { _, value, fromUser ->
            if (fromUser) throttled(-1) { send("SetFader", "Value" to value.toInt()) }
        }
    }

    private fun throttled(key: Int, action: () -> Unit) {
        val now = System.currentTimeMillis()
        if (now - (lastSent[key] ?: 0L) >= 120) {
            lastSent[key] = now
            action()
        }
    }

    private fun renderMixer(s: JSONObject) {
        b.previewName.text = getString(R.string.preview_caption, nameOf("preview"))
        b.programName.text = getString(R.string.program_caption, nameOf("active"))
        val ftbOn = s.optBoolean("fadeToBlack")
        tint(b.ftb, ftbOn, R.color.rec)
        val tr = s.optJSONArray("transitions") ?: JSONArray()
        if (b.transitions.childCount != tr.length()) {
            b.transitions.removeAllViews()
            for (i in 0 until tr.length()) {
                val btn = MaterialButton(this, null, com.google.android.material.R.attr.materialButtonOutlinedStyle)
                val lp = android.widget.LinearLayout.LayoutParams(0, dp(52), 1f)
                lp.marginStart = if (i == 0) 0 else dp(4)
                btn.layoutParams = lp
                btn.setOnClickListener { tap(it, "Transition${i + 1}") }
                btn.setPadding(dp(2), 0, dp(2), 0)
                b.transitions.addView(btn)
            }
        }
        for (i in 0 until tr.length()) {
            val t = tr.getJSONObject(i)
            (b.transitions.getChildAt(i) as MaterialButton).text = getString(R.string.transition_btn, t.optString("effect"), t.optInt("duration"))
        }
        val keys = inputs.map { it.optInt("key") }
        if (keys != gridKeys) {
            gridKeys = keys
            b.inputsGrid.removeAllViews()
            tiles.clear()
            for (inp in inputs) {
                val key = inp.optInt("key")
                val tile = LayoutInflater.from(this).inflate(R.layout.item_input, b.inputsGrid, false) as MaterialCardView
                val lp = GridLayout.LayoutParams(GridLayout.spec(GridLayout.UNDEFINED), GridLayout.spec(GridLayout.UNDEFINED, 1f))
                lp.width = 0
                lp.setMargins(dp(3), dp(3), dp(3), dp(3))
                tile.layoutParams = lp
                tile.setOnClickListener { v -> numberOf(key)?.let { tap(v, "PreviewInput", "Input" to it) } }
                tile.setOnLongClickListener { v ->
                    v.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                    inputMenu(v, key)
                    true
                }
                tiles[key] = tile
                b.inputsGrid.addView(tile)
            }
        }
        for (inp in inputs) {
            val tile = tiles[inp.optInt("key")] ?: continue
            tile.findViewById<TextView>(R.id.title).text = "${inp.optInt("number")}  ${inp.optString("title")}"
            val color = when {
                inp.optBoolean("active") -> R.color.live
                inp.optBoolean("preview") -> R.color.preview
                else -> R.color.idle
            }
            tile.strokeColor = ContextCompat.getColor(this, color)
        }
    }

    private fun numberOf(key: Int): Int? = inputs.firstOrNull { it.optInt("key") == key }?.optInt("number")

    private fun inputMenu(anchor: View, key: Int) {
        val inp = inputs.firstOrNull { it.optInt("key") == key } ?: return
        val n = inp.optInt("number")
        val menu = PopupMenu(this, anchor)
        menu.menu.add(0, 1, 0, R.string.cut)
        menu.menu.add(0, 2, 1, R.string.quick_play)
        menu.menu.add(0, 3, 2, R.string.to_preview)
        val ov = inp.optJSONArray("overlays") ?: JSONArray()
        val active = (0 until ov.length()).map { ov.getInt(it) }
        for (k in 1..4) {
            menu.menu.add(0, 10 + k, 2 + k, getString(if (k in active) R.string.overlay_off else R.string.overlay_on, k))
        }
        if (inp.optBoolean("hasAudio")) {
            menu.menu.add(0, 20, 10, if (inp.optBoolean("audio")) R.string.audio_off else R.string.audio_on)
        }
        if (inp.has("slides") && !inp.isNull("slides")) {
            menu.menu.add(0, 30, 11, R.string.control_presentation)
        }
        menu.setOnMenuItemClickListener {
            when (it.itemId) {
                1 -> send("CutDirect", "Input" to n)
                2 -> send("QuickPlay", "Input" to n)
                3 -> send("PreviewInput", "Input" to n)
                in 11..14 -> send("OverlayInput${it.itemId - 10}", "Input" to n)
                20 -> send("Audio", "Input" to n)
                30 -> {
                    presKey = key
                    b.nav.selectedItemId = R.id.tabPresentation
                }
            }
            true
        }
        menu.show()
    }

    private fun setupPresentation() {
        b.volumeKeys.isChecked = prefs.volumeKeys
        b.keepScreen.isChecked = prefs.keepScreenOn
        b.volumeKeys.setOnCheckedChangeListener { _, on -> prefs.volumeKeys = on }
        b.keepScreen.setOnCheckedChangeListener { _, on ->
            prefs.keepScreenOn = on
            applyKeepScreen()
        }
        b.presPrev.setOnClickListener { slide(it, "PreviousItem") }
        b.presNext.setOnClickListener { slide(it, "NextItem") }
        b.presFirst.setOnClickListener { slide(it, "SelectIndex", 1) }
        b.presLast.setOnClickListener { slide(it, "LastItem") }
        b.presUp.setOnClickListener { slide(it, "ScrollUp") }
        b.presDown.setOnClickListener { slide(it, "ScrollDown") }
        b.presOnAir.setOnClickListener { v -> presNumber()?.let { tap(v, "QuickPlay", "Input" to it) } }
        b.presPreview.setOnClickListener { v -> presNumber()?.let { tap(v, "PreviewInput", "Input" to it) } }
        b.presList.setOnCheckedStateChangeListener { group, ids ->
            val id = ids.firstOrNull() ?: return@setOnCheckedStateChangeListener
            val chip = group.findViewById<Chip>(id) ?: return@setOnCheckedStateChangeListener
            presKey = chip.tag as? Int
            renderPresentation()
        }
    }

    private fun presNumber(): Int? = presKey?.let { numberOf(it) }

    private fun slide(v: View?, function: String, value: Int? = null) {
        val n = presNumber() ?: return
        v?.performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY)
        if (value != null) send(function, "Input" to n, "Value" to value) else send(function, "Input" to n)
    }

    private fun renderPresentation() {
        val pres = inputs.filter { it.has("slides") && !it.isNull("slides") }
        val keys = pres.map { it.optInt("key") }
        if (presKey !in keys) {
            presKey = pres.firstOrNull { it.optBoolean("active") }?.optInt("key")
                ?: pres.firstOrNull { it.optBoolean("preview") }?.optInt("key")
                ?: keys.firstOrNull()
        }
        if (keys != presKeys) {
            presKeys = keys
            b.presList.removeAllViews()
            for (p in pres) {
                val chip = Chip(this).apply {
                    id = View.generateViewId()
                    tag = p.optInt("key")
                    text = "${p.optInt("number")}  ${p.optString("title")}"
                    isCheckable = true
                }
                b.presList.addView(chip)
            }
        }
        for (i in 0 until b.presList.childCount) {
            val chip = b.presList.getChildAt(i) as Chip
            if ((chip.tag as? Int) == presKey && !chip.isChecked) chip.isChecked = true
        }
        val has = pres.isNotEmpty()
        b.presEmpty.visibility = if (has) View.GONE else View.VISIBLE
        listOf(b.presPrev, b.presNext, b.presFirst, b.presLast, b.presOnAir, b.presPreview).forEach { it.isEnabled = has }
        val cur = pres.firstOrNull { it.optInt("key") == presKey }
        val sl = cur?.optJSONObject("slides")
        if (cur == null || sl == null) {
            b.presCounter.text = ""
            b.presLabel.text = ""
            b.presState.text = ""
            b.presUp.isEnabled = false
            b.presDown.isEnabled = false
            return
        }
        b.presCounter.text = getString(R.string.slide_counter, sl.optInt("index"), sl.optInt("count"))
        b.presLabel.text = sl.optString("label")
        b.presUp.isEnabled = true
        b.presDown.isEnabled = true
        val (text, color) = when {
            cur.optBoolean("active") -> getString(R.string.state_on_air) to R.color.live
            cur.optBoolean("preview") -> getString(R.string.state_preview) to R.color.preview
            else -> getString(R.string.state_off) to R.color.idle_text
        }
        b.presState.text = text
        b.presState.setTextColor(ContextCompat.getColor(this, color))
    }

    @SuppressLint("SetTextI18n")
    private fun renderAudio(s: JSONObject) {
        val withAudio = inputs.filter { it.optBoolean("hasAudio") }
        val keys = listOf(-1) + withAudio.map { it.optInt("key") }
        if (keys != audioKeys) {
            audioKeys = keys
            b.audioList.removeAllViews()
            audioRows.clear()
            for (k in keys) {
                val row = LayoutInflater.from(this).inflate(R.layout.item_audio, b.audioList, false)
                val slider = row.findViewById<Slider>(R.id.volume)
                slider.addOnSliderTouchListener(object : Slider.OnSliderTouchListener {
                    override fun onStartTrackingTouch(slider: Slider) {
                        dragging.add(k)
                    }

                    override fun onStopTrackingTouch(slider: Slider) {
                        dragging.remove(k)
                        sendVolume(k, slider.value.toInt())
                    }
                })
                slider.addOnChangeListener { _, value, fromUser ->
                    if (fromUser) throttled(k) { sendVolume(k, value.toInt()) }
                }
                row.findViewById<MaterialButton>(R.id.mute).setOnClickListener { v ->
                    if (k == -1) {
                        val muted = state?.optJSONObject("master")?.optBoolean("muted") ?: false
                        tap(v, if (muted) "MasterAudioOn" else "MasterAudioOff")
                    } else {
                        numberOf(k)?.let { tap(v, "Audio", "Input" to it) }
                    }
                }
                audioRows[k] = row
                b.audioList.addView(row)
            }
            if (withAudio.isEmpty()) {
                b.audioList.addView(TextView(this).apply {
                    text = getString(R.string.no_audio_inputs)
                    setPadding(dp(4), dp(12), dp(4), dp(4))
                })
            }
        }
        val master = s.optJSONObject("master")
        audioRows[-1]?.let { row ->
            row.findViewById<TextView>(R.id.name).text = "MASTER"
            updateAudioRow(row, -1, master?.optDouble("volume", 100.0) ?: 100.0, master?.optBoolean("muted") ?: false)
        }
        for (inp in withAudio) {
            val k = inp.optInt("key")
            val row = audioRows[k] ?: continue
            row.findViewById<TextView>(R.id.name).text = "${inp.optInt("number")}  ${inp.optString("title")}"
            updateAudioRow(row, k, inp.optDouble("volume", 100.0), !inp.optBoolean("audio"))
        }
    }

    private fun updateAudioRow(row: View, key: Int, volume: Double, muted: Boolean) {
        val slider = row.findViewById<Slider>(R.id.volume)
        if (key !in dragging) slider.value = volume.toFloat().coerceIn(0f, 100f)
        val mute = row.findViewById<MaterialButton>(R.id.mute)
        mute.isChecked = muted
        tint(mute, muted, R.color.rec)
    }

    private fun sendVolume(key: Int, value: Int) {
        if (key == -1) send("SetMasterVolume", "Value" to value)
        else numberOf(key)?.let { send("SetVolume", "Input" to it, "Value" to value) }
    }

    private fun setupOutput() {
        b.record.setOnClickListener { tap(it, "StartStopRecording") }
        b.stream.setOnClickListener { tap(it, "StartStopStreaming") }
        b.multiCorder.setOnClickListener {
            val on = state?.optBoolean("multiCorder") ?: false
            tap(it, if (on) "StopMultiCorder" else "StartMultiCorder")
        }
        b.playlist.setOnClickListener {
            val on = state?.optBoolean("playList") ?: false
            tap(it, if (on) "StopPlaylist" else "StartPlaylist")
        }
        b.snapshot.setOnClickListener { tap(it, "Snapshot") }
        b.overlaysOff.setOnClickListener { tap(it, "OverlayInputAllOff") }
    }

    private fun renderOutput(s: JSONObject) {
        val rec = s.optBoolean("recording")
        val str = s.optBoolean("streaming")
        val mc = s.optBoolean("multiCorder")
        val pl = s.optBoolean("playList")
        tint(b.record, rec, R.color.rec)
        tint(b.stream, str, R.color.rec)
        tint(b.multiCorder, mc, R.color.rec)
        tint(b.playlist, pl, R.color.live)
        b.record.text = getString(if (rec) R.string.record_on else R.string.record)
        b.stream.text = getString(if (str) R.string.stream_on else R.string.stream)
        b.outputStatus.text = getString(
            R.string.output_status,
            serverName,
            s.optString("lang").uppercase(),
            inputs.size,
        )
    }

    private fun tint(btn: MaterialButton, on: Boolean, color: Int) {
        if (on) {
            btn.backgroundTintList = ColorStateList.valueOf(ContextCompat.getColor(this, color))
            btn.setTextColor(ContextCompat.getColor(this, android.R.color.white))
        } else {
            btn.backgroundTintList = ColorStateList.valueOf(ContextCompat.getColor(this, android.R.color.transparent))
            btn.setTextColor(ContextCompat.getColor(this, R.color.idle_text))
        }
    }

    private fun applyKeepScreen() {
        if (prefs.keepScreenOn) window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        else window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent?): Boolean {
        if (page == R.id.tabPresentation && prefs.volumeKeys && presKey != null) {
            when (keyCode) {
                KeyEvent.KEYCODE_VOLUME_DOWN -> {
                    slide(null, "NextItem")
                    return true
                }
                KeyEvent.KEYCODE_VOLUME_UP -> {
                    slide(null, "PreviousItem")
                    return true
                }
            }
        }
        return super.onKeyDown(keyCode, event)
    }

    private fun dp(v: Int) = (v * resources.displayMetrics.density).toInt()
}
