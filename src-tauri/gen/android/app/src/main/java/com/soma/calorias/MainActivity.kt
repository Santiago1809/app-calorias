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
      view.setPadding(0, maxOf(bars.top, cutout.top), 0, 0)
      WindowInsetsCompat.Builder(insets)
        .setInsets(
          WindowInsetsCompat.Type.systemBars(),
          Insets.of(bars.left, 0, bars.right, bars.bottom),
        )
        .setInsets(
          WindowInsetsCompat.Type.displayCutout(),
          Insets.of(cutout.left, 0, cutout.right, cutout.bottom),
        )
        .build()
    }
  }
}
