package com.onx.app

import android.content.Intent
import android.os.Bundle
import android.system.Os
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import com.chaquo.python.Python
import com.chaquo.python.android.AndroidPlatform

class MainActivity : TauriActivity() {
  private var web: WebView? = null

  /** Funciones nativas que la interfaz (web) puede pedir: window.OnxAndroid.* */
  inner class Bridge {
    @JavascriptInterface
    fun login() {
      runOnUiThread {
        launchActivityForResult(Intent(this@MainActivity, LoginActivity::class.java)) { r ->
          val n = r?.data?.getIntExtra("n", 0) ?: 0
          val ok = r?.resultCode == RESULT_OK
          web?.evaluateJavascript("window.onxLoginDone && window.onxLoginDone($ok,$n)", null)
        }
      }
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    web = webView
    webView.addJavascriptInterface(Bridge(), "OnxAndroid")
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    val home = filesDir.absolutePath
    java.io.File(filesDir, ".onx").mkdirs()
    // Carpeta privada de la app: el lado Rust la usa como "home" (ONX_HOME/.onx)
    Os.setenv("ONX_HOME", home, true)
    // Variables que lee el motor de Python (music.py)
    Os.setenv("ONX_ANDROID", "1", true)
    Os.setenv("ONX_COOKIES", "$home/.onx/cookies.txt", true)
    Os.setenv("ONX_VCACHE", "$home/.onx/video_cache", true)
    Os.setenv("ONX_QJS", applicationInfo.nativeLibraryDir + "/libqjs.so", true)
    // Puerto viejo de una sesion anterior
    java.io.File(filesDir, ".onx/engine.json").delete()
    // Motor de musica (Python): arranca aqui y escucha en 127.0.0.1
    try {
      if (!Python.isStarted()) Python.start(AndroidPlatform(this))
      Python.getInstance().getModule("music").callAttr("start_android", home)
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
