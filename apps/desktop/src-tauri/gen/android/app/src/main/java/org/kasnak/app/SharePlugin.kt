package org.kasnak.app

import android.app.Activity
import android.content.Intent
import android.net.Uri
import androidx.core.content.FileProvider
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import java.io.File

@InvokeArg
internal class ShareArgs {
  lateinit var files: List<String>
}

/** Offers files in the app's cache to other apps (src-tauri/src/mobile.rs, PLAN.md D-121). */
@TauriPlugin
class SharePlugin(private val activity: Activity) : Plugin(activity) {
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
