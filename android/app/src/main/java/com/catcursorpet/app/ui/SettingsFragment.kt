package com.catcursorpet.app.ui

import android.content.SharedPreferences
import android.os.Bundle
import androidx.preference.ListPreference
import androidx.preference.Preference
import androidx.preference.PreferenceFragmentCompat
import androidx.preference.PreferenceManager
import com.catcursorpet.app.R
import com.catcursorpet.app.SettingsMapping
import com.catcursorpet.app.Tuning
import com.catcursorpet.app.service.PetState

/** The A6 settings screen. The service watches the same SharedPreferences, so a change applies at once. */
class SettingsFragment : PreferenceFragmentCompat() {
    private val stateListener = { refreshSoundRow() }
    private lateinit var prefs: SharedPreferences
    private var maxExtraCats = 0

    override fun onCreatePreferences(savedInstanceState: Bundle?, rootKey: String?) {
        setPreferencesFromResource(R.xml.preferences, rootKey)
        prefs = PreferenceManager.getDefaultSharedPreferences(requireContext())
        maxExtraCats = requireContext().assets.open(Tuning.ASSET).use { Tuning.parse(it.reader().readText()) }.maxExtraCats

        findPreference<ListPreference>(SettingsMapping.COAT)!!.apply {
            entries = SettingsMapping.COATS.map { it.second }.toTypedArray()
            entryValues = SettingsMapping.COATS.map { it.first }.toTypedArray()
        }
        findPreference<Preference>("extraCatsAdd")!!.setOnPreferenceClickListener {
            setExtraCats(extraCats() + 1); true
        }
        findPreference<Preference>("extraCatsClear")!!.setOnPreferenceClickListener {
            setExtraCats(0); true
        }
        refreshExtraCats()
    }

    override fun onStart() {
        super.onStart()
        PetState.addListener(stateListener)
        refreshSoundRow()
    }

    override fun onStop() {
        PetState.removeListener(stateListener)
        super.onStop()
    }

    private fun extraCats() = prefs.getInt(SettingsMapping.EXTRA_CATS, SettingsMapping.DEFAULT_EXTRA_CATS)

    private fun setExtraCats(n: Int) {
        prefs.edit().putInt(SettingsMapping.EXTRA_CATS, n.coerceIn(0, maxExtraCats)).apply()
        refreshExtraCats()
    }

    private fun refreshExtraCats() {
        findPreference<Preference>("extraCatsInfo")!!.summary = extraCats().coerceIn(0, maxExtraCats).toString()
        findPreference<Preference>("extraCatsAdd")!!.isEnabled = extraCats() < maxExtraCats
        findPreference<Preference>("extraCatsClear")!!.isEnabled = extraCats() > 0
    }

    private fun refreshSoundRow() {
        findPreference<Preference>(SettingsMapping.SOUND)?.summary =
            if (PetState.soundUnavailable) getString(R.string.sound_unavailable) else null
    }
}
