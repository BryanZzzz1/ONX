package com.onx.app

import android.content.Intent
import android.content.pm.ActivityInfo
import android.os.Bundle
import android.system.Os
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.core.view.WindowInsetsCompat
import com.chaquo.python.Python
import com.chaquo.python.android.AndroidPlatform

class MainActivity : TauriActivity() {
  private var web: WebView? = null
  @Volatile private var bgPlay = false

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

    /** Reproducción en segundo plano: notificación con controles y servicio en primer plano. */
    @JavascriptInterface
    fun media(active: Boolean, playing: Boolean, title: String, artist: String, art: String) {
      bgPlay = active && playing
      val i = Intent(this@MainActivity, PlaybackService::class.java)
      if (!active) { stopService(i); return }
      i.putExtra("title", title).putExtra("artist", artist).putExtra("playing", playing).putExtra("art", art)
      try { if (android.os.Build.VERSION.SDK_INT >= 26) startForegroundService(i) else startService(i) } catch (_: Throwable) {}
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
      return "${(i?.top ?: (28 * d).toInt()) / d},${(i?.bottom ?: 0) / d},${(i?.left ?: 0) / d},${(i?.right ?: 0) / d}"
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    web = webView
    MediaBus.web = webView
    webView.addJavascriptInterface(Bridge(), "OnxAndroid")
    webView.addJavascriptInterface(Insets(), "OnxInsets")
  }

  // Con la pantalla apagada o la app en segundo plano, el WebView no debe pausar el audio
  override fun onPause() {
    super.onPause()
    if (bgPlay) { web?.onResume(); web?.resumeTimers() }
    web?.evaluateJavascript("window.onxBg && window.onxBg(true)", null)
  }

  override fun onResume() {
    super.onResume()
    web?.evaluateJavascript("window.onxBg && window.onxBg(false)", null)
  }

  override fun onStop() {
    super.onStop()
    if (bgPlay) { web?.onResume(); web?.resumeTimers() }
    web?.evaluateJavascript("window.onxBg && window.onxBg(true)", null)
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    if (android.os.Build.VERSION.SDK_INT >= 33) requestPermissions(arrayOf(android.Manifest.permission.POST_NOTIFICATIONS), 11)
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
    // Cámara en la pantalla (muesca, agujero en una esquina, isla): se dibuja hasta el borde y la web respeta el hueco
    if (android.os.Build.VERSION.SDK_INT >= 28) {
      window.attributes = window.attributes.apply { layoutInDisplayCutoutMode = android.view.WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES }
    }
    // Atrás (botón o gesto): navega dentro de la app; si no hay nada que cerrar, pasa a segundo plano SIN cerrar ni pausar la música
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        val w = web
        if (w == null) { moveTaskToBack(true); return }
        w.evaluateJavascript("(window.onxBack ? window.onxBack() : false)") { r -> if (r != "true") moveTaskToBack(true) }
      }
    })
    window.decorView.setBackgroundColor(0xFF0B0A10.toInt())
    WindowCompat.getInsetsController(window, window.decorView).isAppearanceLightStatusBars = false
    WindowCompat.getInsetsController(window, window.decorView).isAppearanceLightNavigationBars = false
  }
}
