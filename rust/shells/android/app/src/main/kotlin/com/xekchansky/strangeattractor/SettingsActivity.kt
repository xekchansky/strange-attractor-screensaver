package com.xekchansky.strangeattractor

import android.app.Activity
import android.app.WallpaperManager
import android.content.ComponentName
import android.content.Intent
import android.os.Bundle
import android.view.ViewGroup
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.CheckBox
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.Spinner
import android.widget.Switch
import android.widget.TextView
import android.widget.Toast
import org.json.JSONArray

/**
 * The wallpaper picker.
 *
 * The list comes from the native catalog, so the picker can only offer what
 * the player can actually run. The system wallpaper picker opens this activity
 * through `android:settingsActivity` in `res/xml/wallpaper.xml`; the launcher
 * icon opens the same screen, with an extra button that sets the wallpaper.
 *
 * When the catalog cannot be listed the screen cannot show a model honestly,
 * so Save is unavailable and the stored values stay untouched.
 */
class SettingsActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val ids = mutableListOf("")
        val labels = mutableListOf(getString(R.string.attractor_random))
        NativeBridge.catalog()?.let { json ->
            runCatching { JSONArray(json) }.getOrNull()?.let { array ->
                for (index in 0 until array.length()) {
                    val entry = array.getJSONObject(index)
                    ids.add(entry.getString("id"))
                    labels.add(entry.getString("name"))
                }
            }
        }
        val catalogIds = ids.drop(1)
        val stored = Preferences.load(this)

        val margin = (24 * resources.displayMetrics.density).toInt()
        val content =
            LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(margin, margin, margin, margin)
            }
        val scroll = ScrollView(this).apply { addView(content) }

        fun label(textId: Int): TextView = TextView(this).apply { text = getString(textId) }

        fun fullWidth(): LinearLayout.LayoutParams =
            LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
            )

        content.addView(label(R.string.settings_intro))

        if (!SettingsModel.canSave(catalogIds)) {
            content.addView(label(R.string.settings_catalog_error))
            content.addView(
                Button(this).apply {
                    text = getString(R.string.set_wallpaper)
                    setOnClickListener { setWallpaper() }
                },
            )
            setContentView(scroll)
            return
        }

        val pinSpinner =
            Spinner(this).apply {
                adapter =
                    ArrayAdapter(
                        this@SettingsActivity,
                        android.R.layout.simple_spinner_item,
                        labels,
                    ).apply { setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item) }
                setSelection(stored.pin?.let { ids.indexOf(it).coerceAtLeast(0) } ?: 0)
            }
        content.addView(label(R.string.pin_title))
        content.addView(pinSpinner, fullWidth())

        content.addView(label(R.string.pool_title))
        val initialChecks = SettingsModel.checked(stored.pool, catalogIds)
        val checks =
            catalogIds.mapIndexed { index, _ ->
                val check =
                    CheckBox(this).apply {
                        text = labels[index + 1]
                        isChecked = initialChecks[index]
                    }
                content.addView(check)
                check
            }
        content.addView(
            LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                addView(
                    Button(this@SettingsActivity).apply {
                        text = getString(R.string.select_all)
                        setOnClickListener { checks.forEach { it.isChecked = true } }
                    },
                )
                addView(
                    Button(this@SettingsActivity).apply {
                        text = getString(R.string.clear_all)
                        setOnClickListener { checks.forEach { it.isChecked = false } }
                    },
                )
            },
        )

        val modeValues = SettingsModel.colorModeValues()
        val modeLabels =
            listOf(
                getString(R.string.color_mode_default),
                getString(R.string.color_mode_trail),
                getString(R.string.color_mode_age),
                getString(R.string.color_mode_depth),
                getString(R.string.color_mode_spatial),
            )
        val modeSpinner =
            Spinner(this).apply {
                adapter =
                    ArrayAdapter(
                        this@SettingsActivity,
                        android.R.layout.simple_spinner_item,
                        modeLabels,
                    ).apply { setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item) }
                setSelection(SettingsModel.colorModeIndex(stored.colorMode))
            }
        content.addView(label(R.string.color_mode_title))
        content.addView(modeSpinner, fullWidth())

        content.addView(label(R.string.overlay_title))
        val overlay =
            Switch(this).apply {
                isChecked = stored.showOverlay
            }
        content.addView(overlay)

        fun save() {
            Preferences.save(
                this,
                SaverSettings(
                    pin = ids[pinSpinner.selectedItemPosition].ifEmpty { null },
                    pool =
                        SettingsModel.pool(
                            checks.map { it.isChecked },
                            catalogIds,
                        ) ?: emptyList(),
                    colorMode = modeValues[modeSpinner.selectedItemPosition],
                    showOverlay = overlay.isChecked,
                ),
            )
        }

        content.addView(
            Button(this).apply {
                text = getString(R.string.save)
                setOnClickListener {
                    save()
                    Toast.makeText(this@SettingsActivity, R.string.saved, Toast.LENGTH_SHORT).show()
                }
            },
        )
        content.addView(
            Button(this).apply {
                text = getString(R.string.set_wallpaper)
                setOnClickListener {
                    save()
                    setWallpaper()
                }
            },
        )

        setContentView(scroll)
    }

    private fun setWallpaper() {
        val intent =
            Intent(WallpaperManager.ACTION_CHANGE_LIVE_WALLPAPER)
                .putExtra(
                    WallpaperManager.EXTRA_LIVE_WALLPAPER_COMPONENT,
                    ComponentName(this, AttractorWallpaperService::class.java),
                )
        startActivity(intent)
    }
}
