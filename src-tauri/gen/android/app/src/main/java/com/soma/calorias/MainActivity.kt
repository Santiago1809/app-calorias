package com.soma.calorias

import android.graphics.Color
import android.os.Bundle
import android.view.View
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge(
      statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
    )
    super.onCreate(savedInstanceState)

    val content = findViewById<View>(android.R.id.content)
    content.setBackgroundColor(Color.parseColor("#0D0D0D"))
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars())
      val cutout = insets.getInsets(WindowInsetsCompat.Type.displayCutout())
      // Edge-to-edge windows are not resized for the keyboard: shrink the page
      // ourselves so the focused field is never hidden behind it.
      val ime = insets.getInsets(WindowInsetsCompat.Type.ime())
      val keyboardOpen = ime.bottom > bars.bottom
      view.setPadding(0, maxOf(bars.top, cutout.top), 0, if (keyboardOpen) ime.bottom else 0)
      val bottomBar = if (keyboardOpen) 0 else bars.bottom
      val bottomCutout = if (keyboardOpen) 0 else cutout.bottom
      WindowInsetsCompat.Builder(insets)
        .setInsets(
          WindowInsetsCompat.Type.systemBars(),
          Insets.of(bars.left, 0, bars.right, bottomBar),
        )
        .setInsets(
          WindowInsetsCompat.Type.displayCutout(),
          Insets.of(cutout.left, 0, cutout.right, bottomCutout),
        )
        .setInsets(WindowInsetsCompat.Type.ime(), Insets.NONE)
        .build()
    }
  }
}
