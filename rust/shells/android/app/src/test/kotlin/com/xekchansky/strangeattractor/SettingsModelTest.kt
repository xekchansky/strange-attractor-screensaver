package com.xekchansky.strangeattractor

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SettingsModelTest {
    private val ids = listOf("lorenz", "rossler", "aizawa")

    @Test
    fun checked_marks_every_row_when_the_pool_is_empty() {
        assertEquals(listOf(true, true, true), SettingsModel.checked(emptyList(), ids))
    }

    @Test
    fun checked_marks_every_row_when_the_pool_is_stale() {
        assertEquals(listOf(true, true, true), SettingsModel.checked(listOf("gone"), ids))
    }

    @Test
    fun checked_marks_the_named_rows_and_ignores_blanks_and_duplicates() {
        assertEquals(
            listOf(false, true, true),
            SettingsModel.checked(listOf(" aizawa ", "rossler", "aizawa", ""), ids),
        )
    }

    @Test
    fun pool_is_absent_when_nothing_is_checked() {
        assertNull(SettingsModel.pool(listOf(false, false, false), ids))
    }

    @Test
    fun pool_is_absent_when_everything_is_checked() {
        assertNull(SettingsModel.pool(listOf(true, true, true), ids))
    }

    @Test
    fun pool_lists_checked_ids_in_catalog_order() {
        assertEquals(listOf("rossler", "aizawa"), SettingsModel.pool(listOf(false, true, true), ids))
    }

    @Test
    fun a_short_check_list_is_padded_with_unchecked_rows() {
        assertEquals(listOf("lorenz"), SettingsModel.pool(listOf(true), ids))
    }

    @Test
    fun color_mode_values_start_with_the_attractor_default() {
        assertEquals(listOf(null, "trail", "age", "depth", "spatial"), SettingsModel.colorModeValues())
    }

    @Test
    fun color_mode_index_falls_back_to_the_default() {
        assertEquals(0, SettingsModel.colorModeIndex(null))
        assertEquals(0, SettingsModel.colorModeIndex("rainbow"))
        assertEquals(2, SettingsModel.colorModeIndex("age"))
    }

    @Test
    fun can_save_needs_at_least_one_row() {
        assertTrue(SettingsModel.canSave(ids))
        assertFalse(SettingsModel.canSave(emptyList()))
    }

    @Test
    fun from_storage_reads_the_four_keys() {
        val settings =
            SettingsModel.fromStorage(
                mapOf(
                    "attractor" to "lorenz",
                    "attractors" to setOf("lorenz", "aizawa"),
                    "color_mode" to "age",
                    "show_overlay" to false,
                ),
            )
        assertEquals(SaverSettings("lorenz", listOf("lorenz", "aizawa"), "age", false), settings)
    }

    @Test
    fun from_storage_ignores_wrong_types_and_missing_keys() {
        val settings =
            SettingsModel.fromStorage(
                mapOf(
                    "attractor" to 7,
                    "attractors" to "lorenz",
                    "color_mode" to 3,
                    "show_overlay" to "no",
                ),
            )
        assertEquals(SaverSettings(null, emptyList(), null, true), settings)
    }

    @Test
    fun from_storage_drops_a_blank_pin_an_unknown_mode_and_non_string_pool_entries() {
        val settings =
            SettingsModel.fromStorage(
                mapOf(
                    "attractor" to "   ",
                    "attractors" to setOf("lorenz", 5),
                    "color_mode" to "rainbow",
                ),
            )
        assertEquals(SaverSettings(null, listOf("lorenz"), null, true), settings)
    }

    @Test
    fun to_storage_writes_only_non_defaults() {
        assertEquals(
            emptyMap<String, Any>(),
            SettingsModel.toStorage(SaverSettings(null, emptyList(), null, true)),
        )
        assertEquals(
            mapOf(
                "attractor" to "lorenz",
                "attractors" to setOf("lorenz"),
                "color_mode" to "age",
                "show_overlay" to false,
            ),
            SettingsModel.toStorage(SaverSettings("lorenz", listOf("lorenz"), "age", false)),
        )
    }

    @Test
    fun storage_round_trips_through_the_model() {
        val settings = SaverSettings("aizawa", listOf("aizawa", "hadley"), "spatial", false)
        assertEquals(settings, SettingsModel.fromStorage(SettingsModel.toStorage(settings)))
    }
}
