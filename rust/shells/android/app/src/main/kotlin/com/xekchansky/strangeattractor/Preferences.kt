package com.xekchansky.strangeattractor

import android.content.Context

/**
 * The settings, stored where Android keeps per-app preferences.
 *
 * The keys and their meanings match the desktop shells' `settings.json`, so
 * the same vocabulary describes every platform. The rules and the type
 * tolerance live in [SettingsModel]; this object only moves the stored map in
 * and out of `SharedPreferences`.
 */
object Preferences {
    private const val FILE_NAME = "settings"

    /** The four storage keys, in the order the picker removes them on save. */
    private val KEYS = listOf("attractor", "attractors", "color_mode", "show_overlay")

    /** The saved model; a missing or unreadable entry falls back to its default. */
    fun load(context: Context): SaverSettings =
        SettingsModel.fromStorage(
            context
                .getSharedPreferences(FILE_NAME, Context.MODE_PRIVATE)
                .all,
        )

    /** Replace the saved model, dropping the keys that hold defaults. */
    fun save(context: Context, settings: SaverSettings) {
        val editor =
            context
                .getSharedPreferences(FILE_NAME, Context.MODE_PRIVATE)
                .edit()
        for (key in KEYS) {
            editor.remove(key)
        }
        for ((key, value) in SettingsModel.toStorage(settings)) {
            when (value) {
                is String -> editor.putString(key, value)
                is Boolean -> editor.putBoolean(key, value)
                is Set<*> -> editor.putStringSet(key, value.filterIsInstance<String>().toSet())
                else -> error("unsupported settings value for $key")
            }
        }
        editor.apply()
    }
}
