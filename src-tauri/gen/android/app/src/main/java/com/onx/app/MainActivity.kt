package com.onx.app

import android.os.Bundle
import android.system.Os
import androidx.activity.enableEdgeToEdge
import com.chaquo.python.Python
import com.chaquo.python.android.AndroidPlatform

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    // Carpeta privada de la app: el lado Rust la usa como "home" (ONX_HOME/.onx)
    Os.setenv("ONX_HOME", filesDir.absolutePath, true)
    // Motor de música (Python): arranca aquí y escucha en 127.0.0.1
    try {
      if (!Python.isStarted()) Python.start(AndroidPlatform(this))
      Python.getInstance().getModule("music").callAttr("start_android", filesDir.absolutePath)
    } catch (e: Throwable) {
      // No cerrar la app: guardar el error para verlo en Ajustes
      java.io.File(filesDir, "engine-error.txt").writeText(e.stackTraceToString())
    }
    super.onCreate(savedInstanceState)
  }
}
