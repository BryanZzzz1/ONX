package com.onx.app

import android.os.Bundle
import android.system.Os
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import com.chaquo.python.Python
import com.chaquo.python.android.AndroidPlatform

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    // Carpeta privada de la app: el lado Rust la usa como "home" (ONX_HOME/.onx)
    Os.setenv("ONX_HOME", filesDir.absolutePath, true)
    // Puerto viejo de una sesion anterior
    java.io.File(filesDir, ".onx/engine.json").delete()
    // Motor de musica (Python): arranca aqui y escucha en 127.0.0.1
    try {
      if (!Python.isStarted()) Python.start(AndroidPlatform(this))
      Python.getInstance().getModule("music").callAttr("start_android", filesDir.absolutePath)
    } catch (e: Throwable) {
      // No cerrar la app: guardar el error para revisarlo
      java.io.File(filesDir, "engine-error.txt").writeText(e.stackTraceToString())
    }
    super.onCreate(savedInstanceState)
    // Dejar la web debajo de la barra de estado y arriba de los botones del sistema
    ViewCompat.setOnApplyWindowInsetsListener(findViewById(android.R.id.content)) { v, insets ->
      val b = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
      v.setPadding(b.left, b.top, b.right, b.bottom)
      insets
    }
  }
}
