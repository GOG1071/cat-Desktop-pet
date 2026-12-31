package com.catcursorpet.app.ui

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.view.View
import android.widget.Button
import android.widget.TextView
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import com.catcursorpet.app.BuildConfig
import com.catcursorpet.app.R
import com.catcursorpet.app.service.PetService
import com.catcursorpet.app.service.PetState

/** Settings screen, overlay-permission card, "Start cats" / "Stop cats" (PACK steps 2-4, 9). */
class MainActivity : AppCompatActivity() {
    private lateinit var card: View
    private lateinit var cardText: TextView
    private lateinit var start: Button
    private lateinit var notificationsNote: View
    private var askedOverlay = false
    private var askedNotifications = false
    private val stateListener = { refresh() }

    private val notificationsResult = registerForActivityResult(ActivityResultContracts.RequestPermission()) {
        askedNotifications = true
        startCats()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_main)
        card = findViewById(R.id.permission_card)
        cardText = findViewById(R.id.permission_text)
        start = findViewById(R.id.start_button)
        notificationsNote = findViewById(R.id.notifications_note)
        findViewById<Button>(R.id.allow_button).setOnClickListener {
            askedOverlay = true
            startActivity(Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, Uri.parse("package:$packageName")))
        }
        start.setOnClickListener { onStartClicked() }
        // Debug builds only: `autostart=1` starts the cats without the button (contract A5).
        if (BuildConfig.DEBUG && savedInstanceState == null && intent.extras?.get(EXTRA_AUTOSTART)?.toString() == "1" &&
            Settings.canDrawOverlays(this)
        ) startCats()
    }

    override fun onStart() {
        super.onStart()
        PetState.addListener(stateListener)
    }

    override fun onStop() {
        PetState.removeListener(stateListener)
        super.onStop()
    }

    override fun onResume() {
        super.onResume()
        refresh()
    }

    private fun refresh() {
        val allowed = Settings.canDrawOverlays(this)
        card.visibility = if (allowed) View.GONE else View.VISIBLE
        val text = getString(R.string.card_text)
        cardText.text = if (askedOverlay && !allowed) "$text ${getString(R.string.card_still_off)}" else text
        start.isEnabled = allowed
        start.setText(if (PetState.running) R.string.stop_cats else R.string.start_cats)
        notificationsNote.visibility = if (askedNotifications && !notificationsGranted()) View.VISIBLE else View.GONE
    }

    private fun notificationsGranted() = Build.VERSION.SDK_INT < 33 ||
        checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

    private fun onStartClicked() {
        if (PetState.running) {
            startService(Intent(this, PetService::class.java).setAction(PetService.ACTION_STOP))
        } else if (!notificationsGranted() && !askedNotifications) {
            notificationsResult.launch(Manifest.permission.POST_NOTIFICATIONS)
        } else {
            startCats()
        }
    }

    private fun startCats() {
        ContextCompat.startForegroundService(this, Intent(this, PetService::class.java).setAction(PetService.ACTION_START))
        refresh()
    }

    companion object {
        const val EXTRA_AUTOSTART = "autostart"
    }
}
