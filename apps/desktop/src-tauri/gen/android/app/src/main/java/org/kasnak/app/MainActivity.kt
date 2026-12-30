package org.kasnak.app

import android.os.Bundle
import android.view.ActionMode
import android.view.View
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    // Android draws apps under its bars: keep the page clear of them, of a camera cutout and of the keyboard.
    ViewCompat.setOnApplyWindowInsetsListener(findViewById<View>(android.R.id.content)) { view, insets ->
      val i = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime()
      )
      view.setPadding(i.left, i.top, i.right, i.bottom)
      WindowInsetsCompat.CONSUMED
    }
  }

  private var page: WebView? = null

  override fun onWebViewCreate(webView: WebView) {
    page = webView
  }

  private var bar: ActionMode? = null

  // The web view leaves its "Copy" bar over the app when a finger quickly leaves the field, and brings it back after
  // a window of the system (the save dialog).
  override fun onActionModeStarted(mode: ActionMode) {
    super.onActionModeStarted(mode)
    bar = mode
    closeWhenLeft(mode)
  }

  override fun onActionModeFinished(mode: ActionMode) {
    super.onActionModeFinished(mode)
    if (bar === mode) bar = null
  }

  private fun closeWhenLeft(mode: ActionMode) {
    if (bar !== mode) return
    page?.evaluateJavascript("!String(getSelection()) && document.activeElement?.selectionStart == null") {
      if (it == "true") mode.finish() else page?.postDelayed({ closeWhenLeft(mode) }, 500)
    }
  }
}
