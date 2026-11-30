package com.ferromix.remote

import android.content.Context

class Prefs(context: Context) {
    private val p = context.getSharedPreferences("ferromix-remote", Context.MODE_PRIVATE)

    var host: String
        get() = p.getString("host", "") ?: ""
        set(v) = p.edit().putString("host", v).apply()

    var port: Int
        get() = p.getInt("port", 8088)
        set(v) = p.edit().putInt("port", v).apply()

    var pin: String
        get() = p.getString("pin", "") ?: ""
        set(v) = p.edit().putString("pin", v).apply()

    var name: String
        get() = p.getString("name", "") ?: ""
        set(v) = p.edit().putString("name", v).apply()

    var volumeKeys: Boolean
        get() = p.getBoolean("volumeKeys", true)
        set(v) = p.edit().putBoolean("volumeKeys", v).apply()

    var keepScreenOn: Boolean
        get() = p.getBoolean("keepScreenOn", true)
        set(v) = p.edit().putBoolean("keepScreenOn", v).apply()
}
