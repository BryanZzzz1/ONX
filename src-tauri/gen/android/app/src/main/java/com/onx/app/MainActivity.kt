package com.onx.app

import android.content.Intent
import android.content.pm.ActivityInfo
import android.os.Bundle
import android.system.Os
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.core.view.WindowInsetsCompat
import com.chaquo.python.Python
import com.chaquo.python.android.AndroidPlatform

class MainActivity : TauriActivity() {
  private var web: WebView? = null

  /** Funciones nativas que la interfaz (web) puede pedir: window.OnxAndroid.* */
  inner class Bridge {
    @JavascriptInterface
    fun insets(): String = Insets().insets()

    /** Video a pantalla completa: gira a horizontal y oculta las barras del sistema (como YouTube). */
    @JavascriptInterface
    fun landscape(on: Boolean) {
      runOnUiThread {
        requestedOrientation = if (on) ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE else ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
        val c = WindowCompat.getInsetsController(window, window.decorView)
        c.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        if (on) c.hide(WindowInsetsCompat.Type.systemBars()) else c.show(WindowInsetsCompat.Type.systemBars())
      }
    }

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

  /** Alto de las barras del sistema en px de CSS (la web se dibuja debajo de ellas). */
  inner class Insets {
    @JavascriptInterface
    fun insets(): String {
      val i = ViewCompat.getRootWindowInsets(window.decorView)?.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
      val d = resources.displayMetrics.density
      return "${(i?.top ?: (28 * d).toInt()) / d},${(i?.bottom ?: 0) / d}"
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    web = webView
    webView.addJavascriptInterface(Bridge(), "OnxAndroid")
    webView.addJavascriptInterface(Insets(), "OnxInsets")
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
    // Pantalla completa: la web se dibuja debajo de las barras del sistema (iconos claros)
    WindowCompat.setDecorFitsSystemWindows(window, false)
    window.decorView.setBackgroundColor(0xFF0B0A10.toInt())
    WindowCompat.getInsetsController(window, window.decorView).isAppearanceLightStatusBars = false
    WindowCompat.getInsetsController(window, window.decorView).isAppearanceLightNavigationBars = false
  }
}
