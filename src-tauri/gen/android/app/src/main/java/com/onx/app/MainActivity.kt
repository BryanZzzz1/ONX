package com.onx.app

import android.content.Context
import android.content.Intent
import android.media.AudioManager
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
  @Volatile private var loginHint = ""
  @Volatile private var authUrl = ""
  /** Cuándo la app abrió el inicio de sesión de Google: sin uno reciente, onx://auth se ignora (así ninguna página ni app puede dejar una sesión ajena). */
  @Volatile private var authPending = 0L
  private fun authHostOk(u: String): Boolean = try {
    val p = android.net.Uri.parse(u); val h = p.host ?: ""
    p.scheme == "https" && (h == "accounts.google.com" || h.endsWith(".supabase.co"))
  } catch (_: Throwable) { false }

  /** Funciones nativas que la interfaz (web) puede pedir: window.OnxAndroid.* */
  inner class Bridge {
    @JavascriptInterface
    fun insets(): String = Insets().insets()

    /** Volumen real del teléfono (multimedia), de 0.0 a 1.0. */
    @JavascriptInterface
    fun sysVol(): Double {
      val am = getSystemService(Context.AUDIO_SERVICE) as AudioManager
      val mx = am.getStreamMaxVolume(AudioManager.STREAM_MUSIC).coerceAtLeast(1)
      return am.getStreamVolume(AudioManager.STREAM_MUSIC).toDouble() / mx
    }

    @JavascriptInterface
    fun setSysVol(f: Double) {
      val am = getSystemService(Context.AUDIO_SERVICE) as AudioManager
      val mx = am.getStreamMaxVolume(AudioManager.STREAM_MUSIC)
      am.setStreamVolume(AudioManager.STREAM_MUSIC, Math.round(f.coerceIn(0.0, 1.0) * mx).toInt(), 0)
    }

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

    /** Posición y duración (en segundos) de lo que suena, para la barra de tiempo de la pantalla de bloqueo y la notificación. */
    @JavascriptInterface
    fun mediaPos(pos: Double, dur: Double) {
      PlaybackService.setPos((pos * 1000).toLong(), (dur * 1000).toLong())
    }

    /** Notificación de descargas: active=true muestra el avance (pct 0-100, o -1 sin barra); active=false la cierra y deja el aviso final (si text no está vacío). */
    @JavascriptInterface
    fun dlNotify(active: Boolean, title: String, text: String, pct: Int) {
      try {
        val nm = getSystemService(android.content.Context.NOTIFICATION_SERVICE) as android.app.NotificationManager
        if (android.os.Build.VERSION.SDK_INT >= 26) nm.createNotificationChannel(android.app.NotificationChannel("onx_downloads", "Descargas", android.app.NotificationManager.IMPORTANCE_LOW).apply { setShowBadge(false) })
        val open = android.app.PendingIntent.getActivity(this@MainActivity, 1, Intent(this@MainActivity, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_NEW_TASK), android.app.PendingIntent.FLAG_IMMUTABLE)
        val b = if (android.os.Build.VERSION.SDK_INT >= 26) android.app.Notification.Builder(this@MainActivity, "onx_downloads") else android.app.Notification.Builder(this@MainActivity)
        b.setSmallIcon(R.drawable.ic_stat_onx).setContentTitle(title).setContentText(text).setContentIntent(open).setShowWhen(false)
        if (active) {
          b.setOngoing(true).setOnlyAlertOnce(true)
          if (pct >= 0) b.setProgress(100, pct.coerceIn(0, 100), false) else b.setProgress(0, 0, true)
          nm.notify(4108, b.build())
        } else if (text.isNotEmpty()) {
          b.setOngoing(false).setAutoCancel(true).setProgress(0, 0, false)
          nm.notify(4108, b.build())
        } else nm.cancel(4108)
      } catch (_: Throwable) {}
    }

    /** Abre en el navegador del teléfono solo los enlaces de ayuda que la app conoce. */
    @JavascriptInterface
    fun openUrl(url: String): Boolean {
      if (url != "https://exportify.app/" && url != "https://github.com/BryanZzzz1/OID/releases/latest") return false
      return try { startActivity(Intent(Intent.ACTION_VIEW, android.net.Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)); true } catch (_: Throwable) { false }
    }

    /** Lo último que llegó por onx://cancion o onx://c ("tipo:id"); se entrega una sola vez. */
    @JavascriptInterface
    fun takeShared(): String { val s = shared; shared = ""; return s }

    /** PNG del marcador (base64) -> bytes, solo si de verdad es un PNG y no es enorme. */
    private fun pngBytes(b64: String): ByteArray? = try {
      if (b64.length > 6_000_000) null else {
        val b = android.util.Base64.decode(b64, android.util.Base64.DEFAULT)
        if (b.size > 8 && b[0] == 0x89.toByte() && b[1] == 'P'.code.toByte() && b[2] == 'N'.code.toByte() && b[3] == 'G'.code.toByte()) b else null
      }
    } catch (_: Throwable) { null }
    private fun pngName(n: String): String = (n.replace(Regex("[^A-Za-z0-9_-]+"), "_").take(40).ifEmpty { "marcador" }) + ".png"

    /** Guarda la imagen del marcador en la galería (Imágenes/ONX). */
    @JavascriptInterface
    fun savePng(name: String, b64: String): Boolean {
    return try {
      val b = pngBytes(b64) ?: return false
      val v = android.content.ContentValues().apply {
        put(android.provider.MediaStore.Images.Media.DISPLAY_NAME, pngName(name))
        put(android.provider.MediaStore.Images.Media.MIME_TYPE, "image/png")
        put(android.provider.MediaStore.Images.Media.RELATIVE_PATH, "Pictures/ONX")
        put(android.provider.MediaStore.Images.Media.IS_PENDING, 1)
      }
      val r = contentResolver
      val u = r.insert(android.provider.MediaStore.Images.Media.EXTERNAL_CONTENT_URI, v) ?: return false
      r.openOutputStream(u)?.use { it.write(b) } ?: return false
      v.clear(); v.put(android.provider.MediaStore.Images.Media.IS_PENDING, 0); r.update(u, v, null, null)
      true
    } catch (_: Throwable) { false }
    }

    /** Abre el menú de compartir de Android con la imagen del marcador (desde ahí se manda por mensaje o se copia). */
    @JavascriptInterface
    fun sharePng(name: String, b64: String): Boolean {
    return try {
      val b = pngBytes(b64) ?: return false
      val d = java.io.File(cacheDir, "share").apply { mkdirs() }
      d.listFiles()?.forEach { it.delete() }
      val f = java.io.File(d, pngName(name)); f.writeBytes(b)
      val u = androidx.core.content.FileProvider.getUriForFile(this@MainActivity, "$packageName.fileprovider", f)
      val i = Intent(Intent.ACTION_SEND).apply { type = "image/png"; putExtra(Intent.EXTRA_STREAM, u); addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION) }
      runOnUiThread { startActivity(Intent.createChooser(i, "Compartir marcador")) }
      true
    } catch (_: Throwable) { false }
    }

    @JavascriptInterface
    fun version(): String = try { packageManager.getPackageInfo(packageName, 0).versionName ?: "" } catch (_: Throwable) { "" }

    /** Actualización: baja el APK nuevo (avisando el avance a la página) y abre el instalador de Android. */
    @JavascriptInterface
    fun update(url: String) {
      // Solo los archivos publicados de ONX en GitHub (la comprobación de la página no basta: este puente lo puede llamar cualquier script)
      if (!url.startsWith("https://github.com/BryanZzzz1/ONX/releases/download/")) return
      // Sin permiso para instalar: se pide primero y, al volver a la app, la descarga e instalación siguen solas
      if (android.os.Build.VERSION.SDK_INT >= 26 && !packageManager.canRequestPackageInstalls()) {
        pendingUpdate = url
        runOnUiThread {
          web?.evaluateJavascript("window.onxUpdate && window.onxUpdate(-2)", null)
          startActivity(Intent(android.provider.Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, android.net.Uri.parse("package:$packageName")))
        }
        return
      }
      Thread {
        fun js(c: String) = web?.post { web?.evaluateJavascript(c, null) }
        try {
          val dir = java.io.File(cacheDir, "updates").apply { mkdirs(); listFiles()?.forEach { it.delete() } }
          val f = java.io.File(dir, "ONX-update.apk")
          val c = java.net.URL(url).openConnection() as java.net.HttpURLConnection
          c.instanceFollowRedirects = true; c.connectTimeout = 15000; c.readTimeout = 30000
          val total = c.contentLengthLong
          c.inputStream.use { i -> f.outputStream().use { o ->
            val buf = ByteArray(65536); var n: Int; var got = 0L; var last = -1
            while (i.read(buf).also { n = it } > 0) {
              o.write(buf, 0, n); got += n
              val pct = if (total > 0) (got * 100 / total).toInt() else 0
              if (pct != last) { last = pct; js("window.onxUpdate && window.onxUpdate($pct)") }
            }
          } }
          runOnUiThread {
            if (android.os.Build.VERSION.SDK_INT >= 26 && !packageManager.canRequestPackageInstalls()) {
              js("window.onxUpdate && window.onxUpdate(-2)")
              startActivity(Intent(android.provider.Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, android.net.Uri.parse("package:$packageName")))
              return@runOnUiThread
            }
            val uri = androidx.core.content.FileProvider.getUriForFile(this@MainActivity, "$packageName.fileprovider", f)
            startActivity(Intent(Intent.ACTION_VIEW).setDataAndType(uri, "application/vnd.android.package-archive").addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK))
            js("window.onxUpdate && window.onxUpdate(101)")
          }
        } catch (e: Throwable) { js("window.onxUpdate && window.onxUpdate(-1)") }
      }.start()
    }

    /** Cuentas de Google que ya tiene el teléfono: selector nativo («Continuar con Google»). Devuelve el id_token a la página. */
    @JavascriptInterface
    fun googleAccount(webClientId: String, hashedNonce: String) {
      runOnUiThread {
        fun js(c: String) = web?.evaluateJavascript(c, null)
        try {
          val opt = com.google.android.libraries.identity.googleid.GetGoogleIdOption.Builder()
            .setFilterByAuthorizedAccounts(false).setServerClientId(webClientId).setNonce(hashedNonce).setAutoSelectEnabled(false).build()
          val req = androidx.credentials.GetCredentialRequest.Builder().addCredentialOption(opt).build()
          androidx.credentials.CredentialManager.create(this@MainActivity).getCredentialAsync(this@MainActivity, req, null, mainExecutor,
            object : androidx.credentials.CredentialManagerCallback<androidx.credentials.GetCredentialResponse, androidx.credentials.exceptions.GetCredentialException> {
              override fun onResult(result: androidx.credentials.GetCredentialResponse) {
                val c = result.credential
                if (c is androidx.credentials.CustomCredential && c.type == com.google.android.libraries.identity.googleid.GoogleIdTokenCredential.TYPE_GOOGLE_ID_TOKEN_CREDENTIAL) {
                  val t = com.google.android.libraries.identity.googleid.GoogleIdTokenCredential.createFrom(c.data).idToken
                  js("window.onxGoogleToken && window.onxGoogleToken(" + org.json.JSONObject.quote(t) + ",'')")
                } else js("window.onxGoogleToken && window.onxGoogleToken('','tipo')")
              }
              override fun onError(e: androidx.credentials.exceptions.GetCredentialException) {
                val cancel = e is androidx.credentials.exceptions.GetCredentialCancellationException
                js("window.onxGoogleToken && window.onxGoogleToken(''," + org.json.JSONObject.quote((if (cancel) "cancel:" else "err:") + (e.type ?: "")) + ")")
              }
            })
        } catch (e: Throwable) { js("window.onxGoogleToken && window.onxGoogleToken('','err:" + (e.javaClass.simpleName) + "')") }
      }
    }

    /** Correo sugerido para el inicio de sesión de YouTube (ya viene escrito). */
    @JavascriptInterface
    fun hint(email: String) { loginHint = email }

    /** «Entrar con Google»: se abre en el navegador y vuelve a la app por onx://auth */
    @JavascriptInterface
    fun google(url: String) {
      if (!authHostOk(url)) return
      authPending = System.currentTimeMillis()
      runOnUiThread { try { startActivity(Intent(Intent.ACTION_VIEW, android.net.Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) } catch (_: Throwable) {} }
    }

    @JavascriptInterface
    fun login() {
      runOnUiThread {
        val au = authUrl; authUrl = ""
        launchActivityForResult(Intent(this@MainActivity, LoginActivity::class.java).putExtra("hint", loginHint).putExtra("authUrl", au)) { r ->
          val n = r?.data?.getIntExtra("n", 0) ?: 0
          val ok = r?.resultCode == RESULT_OK
          web?.evaluateJavascript("window.onxLoginDone && window.onxLoginDone($ok,$n)", null)
          val frag = r?.data?.getStringExtra("frag")
          if (frag != null) web?.evaluateJavascript("window.onxAuth && window.onxAuth(" + org.json.JSONObject.quote(frag) + ")", null)
        }
      }
    }

    /** Un solo inicio de sesión de Google: conecta YouTube y entra a la cuenta ONX (url = autorización de Supabase). */
    @JavascriptInterface
    fun loginBoth(url: String) { if (!authHostOk(url)) return; authUrl = url; login() }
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
    webView.overScrollMode = android.view.View.OVER_SCROLL_NEVER   // sin el efecto de estiramiento al llegar al borde
    webView.settings.setSupportZoom(false); webView.settings.builtInZoomControls = false; webView.settings.displayZoomControls = false
    webView.addJavascriptInterface(Bridge(), "OnxAndroid")
    webView.addJavascriptInterface(Insets(), "OnxInsets")
  }

  /** Regreso de la cuenta de Google: onx://auth#access_token=… → se lo pasa a la página */
  private fun deliverAuth(i: Intent?) {
    val d = i?.data ?: return
    if (d.scheme != "onx" || d.host != "auth") return
    // Solo se acepta si la app abrió el inicio de sesión hace menos de 3 minutos (y una sola vez)
    if (System.currentTimeMillis() - authPending > 180_000L) return
    authPending = 0L
    val frag = d.fragment ?: d.query ?: ""
    val q = org.json.JSONObject.quote(frag)
    web?.postDelayed({ web?.evaluateJavascript("window.onxAuth && window.onxAuth($q)", null) }, 400)
  }

  /** Marcador musical: onx://cancion/<id> o onx://c/<codigo>. Se valida el formato aquí y la página decide qué hacer (nunca abre URLs arbitrarias). */
  @Volatile private var shared = ""
  private val reCodigo = Regex("^[A-Za-z0-9_-]{11}$")
  private fun deliverShared(i: Intent?) {
    val d = i?.data ?: return
    if (d.scheme != "onx" || (d.host != "cancion" && d.host != "c")) return
    val id = d.pathSegments.firstOrNull() ?: return
    if (!reCodigo.matches(id)) return
    shared = (if (d.host == "cancion") "cancion" else "c") + ":" + id
    web?.postDelayed({ web?.evaluateJavascript("window.onxShared && window.onxShared()", null) }, 400)
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    deliverAuth(intent)
    deliverShared(intent)
  }

  // Con la pantalla apagada o la app en segundo plano, el WebView no debe pausar el audio
  override fun onPause() {
    super.onPause()
    if (bgPlay) { web?.onResume(); web?.resumeTimers() }
    web?.evaluateJavascript("window.onxBg && window.onxBg(true)", null)
  }

  private var pendingUpdate: String? = null

  override fun onResume() {
    super.onResume()
    pendingUpdate?.let { u ->
      if (android.os.Build.VERSION.SDK_INT < 26 || packageManager.canRequestPackageInstalls()) {
        pendingUpdate = null
        web?.evaluateJavascript("window.onxUpdate && window.onxUpdate(0)", null)
        Bridge().update(u)
      }
    }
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
    deliverAuth(intent)
    deliverShared(intent)
    window.decorView.setBackgroundColor(0xFF0B0A10.toInt())
    WindowCompat.getInsetsController(window, window.decorView).isAppearanceLightStatusBars = false
    WindowCompat.getInsetsController(window, window.decorView).isAppearanceLightNavigationBars = false
  }
}
