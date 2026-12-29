package org.kasnak.app

import android.app.Activity
import android.content.ComponentCallbacks
import android.content.Intent
import android.content.res.Configuration
import android.net.Uri
import android.util.Base64
import android.webkit.WebView
import androidx.core.content.FileProvider
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import kotlin.concurrent.thread

@InvokeArg
internal class ShareArgs {
  lateinit var files: List<String>
}

@InvokeArg
internal class WriteArgs {
  lateinit var address: String
  lateinit var base64: String
}

/** Writes to a chosen file, offers files in the app's cache to other apps, and knows whether a real keyboard is connected (src-tauri/src/mobile.rs, PLAN.md D-121). */
@TauriPlugin
class FilesPlugin(private val activity: Activity) : Plugin(activity) {
  private var keyboard = hasKeyboard(activity.resources.configuration)

  private fun hasKeyboard(now: Configuration) =
    now.keyboard != Configuration.KEYBOARD_NOKEYS && now.hardKeyboardHidden != Configuration.HARDKEYBOARDHIDDEN_YES

  override fun load(webView: WebView) {
    super.load(webView)
    activity.registerComponentCallbacks(object : ComponentCallbacks {
      override fun onConfigurationChanged(now: Configuration) {
        if (hasKeyboard(now) == keyboard) return
        keyboard = !keyboard
        webView.evaluateJavascript("window.dispatchEvent(new CustomEvent('kasnak-keyboard', { detail: $keyboard }))", null)
      }

      @Deprecated("Deprecated in Java")
      override fun onLowMemory() {}
    })
  }

  @Command
  fun keyboard(invoke: Invoke) {
    invoke.resolve(JSObject().put("connected", keyboard))
  }

  @Command
  fun write(invoke: Invoke) {
    val args = invoke.parseArgs(WriteArgs::class.java)
    thread {
      try {
        val bytes = Base64.decode(args.base64, Base64.DEFAULT) // first: opening empties the file
        activity.contentResolver.openOutputStream(Uri.parse(args.address), "wt")!!.use { it.write(bytes) }
        invoke.resolve()
      } catch (e: Exception) {
        invoke.reject(e.message ?: e.toString())
      }
    }
  }

  @Command
  fun share(invoke: Invoke) {
    val uris = ArrayList<Uri>(
      invoke.parseArgs(ShareArgs::class.java).files.map {
        FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", File(it))
      }
    )
    val intent =
      if (uris.size == 1) Intent(Intent.ACTION_SEND).putExtra(Intent.EXTRA_STREAM, uris[0])
      else Intent(Intent.ACTION_SEND_MULTIPLE).putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris)
    intent.type = "application/octet-stream"
    intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    activity.startActivity(Intent.createChooser(intent, null))
    invoke.resolve()
  }
}
