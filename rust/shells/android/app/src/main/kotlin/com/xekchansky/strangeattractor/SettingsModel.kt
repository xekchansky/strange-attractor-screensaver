package com.xekchansky.strangeattractor

/**
 * The wallpaper settings and the picker rules.
 *
 * The rules mirror the desktop dialogs: an absent, empty or stale pool means
 * the whole catalog, nothing or everything checked saves no pool, and the
 * colour-mode names are the ones the catalog, CLI and web URL share. The type
 * tolerance lives here rather than in the `SharedPreferences` adapter, so the
 * rules and the storage mapping run on the host JVM without Robolectric.
 */
data class SaverSettings(
    val pin: String?,
    val pool: List<String>,
    val colorMode: String?,
    val showOverlay: Boolean,
)

object SettingsModel {
    private const val KEY_ATTRACTOR = "attractor"
    private const val KEY_ATTRACTORS = "attractors"
    private const val KEY_COLOR_MODE = "color_mode"
    private const val KEY_SHOW_OVERLAY = "show_overlay"

    private val COLOR_MODES: List<String?> = listOf(null, "trail", "age", "depth", "spatial")

    /** The colour-mode spinner's values, starting with "Attractor default". */
    fun colorModeValues(): List<String?> = COLOR_MODES

    /** The spinner index of a saved mode; an unknown value is the default. */
    fun colorModeIndex(colorMode: String?): Int = COLOR_MODES.indexOf(colorMode).coerceAtLeast(0)

    /**
     * Whether each catalog entry is checked in the pool list.
     *
     * An absent, empty or fully stale pool checks every row, exactly as the
     * shared resolver would run the whole catalog.
     */
    fun checked(pool: Collection<String>, ids: List<String>): List<Boolean> {
        val named = pool.map { it.trim() }.filter { it.isNotEmpty() }.toSet()
        if (named.isEmpty() || ids.none { it in named }) {
            return List(ids.size) { true }
        }
        return ids.map { it in named }
    }

    /**
     * The pool to save from the check state.
     *
     * Nothing or everything checked means "every attractor", which is stored
     * as an absent key.
     */
    fun pool(checks: List<Boolean>, ids: List<String>): List<String>? {
        val flags = ids.indices.map { checks.getOrElse(it) { false } }
        val checkedIds = ids.filterIndexed { index, _ -> flags[index] }
        return when {
            checkedIds.isEmpty() || checkedIds.size == ids.size -> null
            else -> checkedIds
        }
    }

    /** Whether the picker can edit the model: it needs at least one row. */
    fun canSave(ids: List<String>): Boolean = ids.isNotEmpty()

    /**
     * Read the model from the preference map.
     *
     * A wrong-typed or unknown value degrades only its own field, so a
     * hand-edited preferences file can neither crash the picker nor reset the
     * user's other choices.
     */
    fun fromStorage(values: Map<String, Any?>): SaverSettings {
        val pin = (values[KEY_ATTRACTOR] as? String)?.trim()?.takeIf { it.isNotEmpty() }
        val pool = (values[KEY_ATTRACTORS] as? Set<*>)?.filterIsInstance<String>() ?: emptyList()
        val colorMode =
            (values[KEY_COLOR_MODE] as? String)
                ?.trim()
                ?.takeIf { mode -> COLOR_MODES.contains(mode) }
        val showOverlay = values[KEY_SHOW_OVERLAY] as? Boolean ?: true
        return SaverSettings(pin, pool, colorMode, showOverlay)
    }

    /**
     * The entries to store: only values that differ from the defaults.
     *
     * The `SharedPreferences` adapter removes the four known keys and writes
     * this map, so an empty map reproduces the file's `{}` default.
     */
    fun toStorage(settings: SaverSettings): Map<String, Any> {
        val stored = mutableMapOf<String, Any>()
        settings.pin?.let { stored[KEY_ATTRACTOR] = it }
        if (settings.pool.isNotEmpty()) {
            stored[KEY_ATTRACTORS] = settings.pool.toSet()
        }
        settings.colorMode?.let { stored[KEY_COLOR_MODE] = it }
        if (!settings.showOverlay) {
            stored[KEY_SHOW_OVERLAY] = false
        }
        return stored
    }
}
