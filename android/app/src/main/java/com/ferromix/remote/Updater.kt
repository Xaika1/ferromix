package com.ferromix.remote

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.widget.Toast
import androidx.appcompat.app.AppCompatActivity
import androidx.lifecycle.lifecycleScope
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

data class Release(val version: String, val page: String, val apkUrl: String, val apkSize: Long, val sha256: String)

object Updater {
    private const val LATEST = "https://api.github.com/repos/Xaika1/ferromix/releases/latest"
    private const val CHECK_INTERVAL_MS = 3 * 60 * 60 * 1000L
    private var busy = false

    fun currentVersion(context: Context): String =
        runCatching { context.packageManager.getPackageInfo(context.packageName, 0).versionName }.getOrNull() ?: "0"

    private fun parts(v: String): List<Long> =
        v.trim().trimStart('v', 'V').split('.', '-', '+').map { it.toLongOrNull() }.takeWhile { it != null }.map { it!! }

    fun isNewer(remote: String, local: String): Boolean {
        val r = parts(remote)
        val l = parts(local)
        if (r.isEmpty()) return false
        for (i in 0 until maxOf(r.size, l.size)) {
            val a = r.getOrElse(i) { 0 }
            val b = l.getOrElse(i) { 0 }
            if (a != b) return a > b
        }
        return false
    }

    private fun get(url: String, timeout: Int): HttpURLConnection {
        val c = URL(url).openConnection() as HttpURLConnection
        c.connectTimeout = timeout
        c.readTimeout = timeout
        c.instanceFollowRedirects = true
        c.setRequestProperty("Accept", "application/vnd.github+json")
        c.setRequestProperty("User-Agent", "FerroMix-Remote")
        return c
    }

    suspend fun latest(): Release = withContext(Dispatchers.IO) {
        val c = get(LATEST, 15000)
        try {
            if (c.responseCode !in 200..299) throw IOException("GitHub HTTP ${c.responseCode}")
            val j = JSONObject(c.inputStream.use { it.readBytes().decodeToString() })
            var url = ""
            var size = 0L
            var sha = ""
            val assets = j.optJSONArray("assets")
            if (assets != null) for (i in 0 until assets.length()) {
                val a = assets.getJSONObject(i)
                val name = a.optString("name")
                if (name.startsWith("FerroMix-Remote") && name.endsWith(".apk")) {
                    url = a.optString("browser_download_url")
                    size = a.optLong("size")
                    sha = a.optString("digest").removePrefix("sha256:").lowercase()
                }
            }
            Release(j.optString("tag_name").trimStart('v', 'V'), j.optString("html_url"), url, size, sha)
        } finally {
            c.disconnect()
        }
    }

    private suspend fun download(context: Context, r: Release, progress: (Int) -> Unit): File = withContext(Dispatchers.IO) {
        val dir = File(context.cacheDir, "update").apply { mkdirs() }
        dir.listFiles()?.forEach { it.delete() }
        val file = File(dir, "FerroMix-Remote-${r.version}.apk")
        val c = get(r.apkUrl, 30000)
        val md = MessageDigest.getInstance("SHA-256")
        try {
            if (c.responseCode !in 200..299) throw IOException("HTTP ${c.responseCode}")
            val total = if (r.apkSize > 0) r.apkSize else c.contentLengthLong
            var done = 0L
            var last = -1
            c.inputStream.use { input ->
                file.outputStream().use { out ->
                    val buf = ByteArray(64 * 1024)
                    while (true) {
                        val n = input.read(buf)
                        if (n < 0) break
                        out.write(buf, 0, n)
                        md.update(buf, 0, n)
                        done += n
                        val p = if (total > 0) (done * 100 / total).toInt() else 0
                        if (p != last) {
                            last = p
                            withContext(Dispatchers.Main) { progress(p) }
                        }
                    }
                }
            }
        } finally {
            c.disconnect()
        }
        if (r.apkSize > 0 && file.length() != r.apkSize) {
            file.delete()
            throw IOException(context.getString(R.string.update_bad_size))
        }
        val hex = md.digest().joinToString("") { "%02x".format(it) }
        if (r.sha256.isNotEmpty() && hex != r.sha256) {
            file.delete()
            throw IOException(context.getString(R.string.update_bad_hash))
        }
        file
    }

    private suspend fun install(context: Context, apk: File) = withContext(Dispatchers.IO) {
        val installer = context.packageManager.packageInstaller
        val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
        params.setAppPackageName(context.packageName)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
        }
        val id = installer.createSession(params)
        installer.openSession(id).use { s ->
            s.openWrite("base.apk", 0, apk.length()).use { out ->
                apk.inputStream().use { it.copyTo(out) }
                s.fsync(out)
            }
            val flags = PendingIntent.FLAG_UPDATE_CURRENT or
                (if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0)
            val intent = Intent(context, InstallReceiver::class.java)
            val pi = PendingIntent.getBroadcast(context, id, intent, flags)
            s.commit(pi.intentSender)
        }
    }

    fun check(activity: AppCompatActivity, manual: Boolean) {
        val prefs = Prefs(activity)
        if (!manual) {
            if (!prefs.autoUpdate) return
            if (System.currentTimeMillis() - prefs.lastUpdateCheck < CHECK_INTERVAL_MS) return
        }
        if (busy) return
        busy = true
        activity.lifecycleScope.launch {
            try {
                val r = latest()
                prefs.lastUpdateCheck = System.currentTimeMillis()
                val current = currentVersion(activity)
                when {
                    r.apkUrl.isNotEmpty() && isNewer(r.version, current) && (manual || prefs.skippedVersion != r.version) -> offer(activity, r, current)
                    manual -> Toast.makeText(activity, activity.getString(R.string.update_latest, current), Toast.LENGTH_LONG).show()
                }
            } catch (e: Exception) {
                if (manual) Toast.makeText(activity, activity.getString(R.string.update_failed, e.message ?: e.javaClass.simpleName), Toast.LENGTH_LONG).show()
            } finally {
                busy = false
            }
        }
    }

    private fun offer(activity: AppCompatActivity, r: Release, current: String) {
        if (activity.isFinishing) return
        MaterialAlertDialogBuilder(activity)
            .setTitle(R.string.update_title)
            .setMessage(activity.getString(R.string.update_message, r.version, current))
            .setPositiveButton(R.string.update_now) { _, _ -> start(activity, r) }
            .setNeutralButton(R.string.update_whats_new) { _, _ ->
                runCatching { activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(r.page))) }
            }
            .setNegativeButton(R.string.update_skip) { _, _ -> Prefs(activity).skippedVersion = r.version }
            .show()
    }

    private fun start(activity: AppCompatActivity, r: Release) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && !activity.packageManager.canRequestPackageInstalls()) {
            MaterialAlertDialogBuilder(activity)
                .setTitle(R.string.update_title)
                .setMessage(R.string.update_allow_sources)
                .setPositiveButton(R.string.update_open_settings) { _, _ ->
                    runCatching {
                        activity.startActivity(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${activity.packageName}")))
                    }
                }
                .setNegativeButton(android.R.string.cancel, null)
                .show()
            return
        }
        val bar = com.google.android.material.progressindicator.LinearProgressIndicator(activity).apply {
            max = 100
            isIndeterminate = false
            setPadding(48, 24, 48, 0)
        }
        val dialog = MaterialAlertDialogBuilder(activity)
            .setTitle(activity.getString(R.string.update_downloading, r.version))
            .setView(bar)
            .setCancelable(false)
            .show()
        activity.lifecycleScope.launch {
            try {
                val apk = download(activity, r) { bar.setProgressCompat(it, true) }
                install(activity, apk)
            } catch (e: Exception) {
                Toast.makeText(activity, activity.getString(R.string.update_failed, e.message ?: e.javaClass.simpleName), Toast.LENGTH_LONG).show()
            } finally {
                dialog.dismiss()
            }
        }
    }
}

class InstallReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        when (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                @Suppress("DEPRECATION")
                val confirm = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableExtra(Intent.EXTRA_INTENT, Intent::class.java)
                } else {
                    intent.getParcelableExtra(Intent.EXTRA_INTENT)
                }
                confirm?.let { context.startActivity(it.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
            }
            PackageInstaller.STATUS_SUCCESS -> {}
            else -> {
                val msg = intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE) ?: ""
                Toast.makeText(context, context.getString(R.string.update_failed, msg), Toast.LENGTH_LONG).show()
            }
        }
    }
}
