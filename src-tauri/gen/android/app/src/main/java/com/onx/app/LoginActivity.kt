package com.onx.app

import android.app.Activity
import android.graphics.Color
import android.os.Bundle
import android.view.Gravity
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.WebChromeClient
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import java.io.File

/** Inicio de sesión en Google/YouTube dentro de la app. Guarda las cookies en cookies.txt (formato Netscape). */
class LoginActivity : Activity() {
  private lateinit var web: WebView
  private var done = false

  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    val root = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setBackgroundColor(Color.parseColor("#0b0a10")) }
    val bar = LinearLayout(this).apply {
      orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
      setPadding(24, 12, 24, 12); setBackgroundColor(Color.parseColor("#1a1424"))
    }
    val hint = TextView(this).apply {
      text = "Inicia sesión con tu cuenta. Al terminar se cierra sola."
      setTextColor(Color.WHITE); textSize = 13f
    }
    bar.addView(hint, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
    bar.addView(Button(this).apply { text = "Ya inicié sesión"; setOnClickListener { finishWithCookies() } })
    web = WebView(this)
    root.addView(bar, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
    root.addView(web, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))
    setContentView(root)
    ViewCompat.setOnApplyWindowInsetsListener(root) { v, insets ->
      val b = insets.getInsets(WindowInsetsCompat.Type.systemBars())
      v.setPadding(b.left, b.top, b.right, b.bottom)
      insets
    }

    val s = web.settings
    s.javaScriptEnabled = true
    s.domStorageEnabled = true
    s.cacheMode = WebSettings.LOAD_DEFAULT
    // Google bloquea los WebView "incrustados": se presenta como un Chrome normal del celular
    s.userAgentString = s.userAgentString.replace("; wv", "").replace(Regex("""Version/\d+\.\d+ """), "")
    CookieManager.getInstance().setAcceptCookie(true)
    CookieManager.getInstance().setAcceptThirdPartyCookies(web, true)
    web.webChromeClient = WebChromeClient()
    web.webViewClient = object : WebViewClient() {
      override fun onPageFinished(view: WebView, url: String) {
        // Ya dentro de YouTube y con la sesión creada → capturar solo
        if (url.contains("youtube.com") && hasSession()) view.postDelayed({ finishWithCookies() }, 1500)
      }
    }
    val mail = intent.getStringExtra("hint") ?: ""
    val hintQ = if (mail.contains("@")) "&Email=" + java.net.URLEncoder.encode(mail, "UTF-8") + "&login_hint=" + java.net.URLEncoder.encode(mail, "UTF-8") else ""
    web.loadUrl("https://accounts.google.com/ServiceLogin?service=youtube&hl=es&continue=https%3A%2F%2Fmusic.youtube.com%2F" + hintQ)
  }

  private fun cookiesOf(url: String): List<Pair<String, String>> {
    val raw = CookieManager.getInstance().getCookie(url) ?: return emptyList()
    return raw.split(";").mapNotNull {
      val i = it.indexOf('=')
      if (i <= 0) null else it.substring(0, i).trim() to it.substring(i + 1).trim()
    }
  }

  private fun hasSession(): Boolean =
    cookiesOf("https://www.youtube.com").any { it.first == "SAPISID" || it.first == "__Secure-3PAPISID" }

  private fun finishWithCookies() {
    if (done) return
    done = true
    CookieManager.getInstance().flush()
    val sb = StringBuilder("# Netscape HTTP Cookie File\n")
    var n = 0
    val groups = mapOf(
      ".youtube.com" to listOf("https://www.youtube.com", "https://music.youtube.com", "https://youtube.com"),
      ".google.com" to listOf("https://www.google.com", "https://accounts.google.com", "https://google.com"),
    )
    val seen = HashSet<String>()
    for ((domain, urls) in groups) {
      for (u in urls) for ((k, v) in cookiesOf(u)) {
        if (seen.add("$domain|$k")) {
          sb.append("$domain\tTRUE\t/\tTRUE\t2147483647\t$k\t$v\n"); n++
        }
      }
    }
    if (hasSession()) {
      File(filesDir, ".onx").mkdirs()
      File(filesDir, ".onx/cookies.txt").writeText(sb.toString())
      setResult(RESULT_OK, intent.putExtra("n", n))
    } else {
      setResult(RESULT_CANCELED)
    }
    finish()
  }
}
