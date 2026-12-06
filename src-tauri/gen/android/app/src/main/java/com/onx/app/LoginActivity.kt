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
      // Fin del inicio de sesión de la cuenta ONX: onx://auth#access_token=… vuelve a la app
      override fun shouldOverrideUrlLoading(view: WebView, request: android.webkit.WebResourceRequest): Boolean {
        val u = request.url
        if (u.scheme == "onx") {
          done = true
          setResult(RESULT_OK, intent.putExtra("n", lastN).putExtra("frag", u.fragment ?: u.query ?: ""))
          finish()
          return true
        }
        return false
      }
      override fun onPageFinished(view: WebView, url: String) {
        if (url.contains("accounts.google.com")) fillEmail(view)
        // Ya dentro de YouTube y con la sesión creada → capturar solo
        if (url.contains("youtube.com") && hasSession()) view.postDelayed({ finishWithCookies() }, 1500)
      }
    }
    mail = intent.getStringExtra("hint") ?: ""
    pickAccount()
  }

  private var mail = ""

  private var prefill = ""
  private var prefilled = false

  /** Escribe el correo en la pantalla de Google y pulsa «Siguiente» (solo queda la contraseña). */
  private fun fillEmail(view: WebView, tries: Int = 0) {
    if (prefill.isEmpty() || prefilled || tries > 6) return
    val js = "(function(e){var i=document.querySelector('input[type=email],input#identifierId');if(!i)return 0;" +
      "var s=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set;s.call(i,e);" +
      "i.dispatchEvent(new Event('input',{bubbles:true}));i.dispatchEvent(new Event('change',{bubbles:true}));" +
      "setTimeout(function(){var b=document.querySelector('#identifierNext button')||document.querySelector('#identifierNext');if(b)b.click();},350);return 1;})(" +
      org.json.JSONObject.quote(prefill) + ")"
    view.evaluateJavascript(js) { r ->
      if (r == "1") prefilled = true else view.postDelayed({ fillEmail(view, tries + 1) }, 700)
    }
  }

  private fun normalLogin(email: String) {
    if (email.contains("@")) prefill = email
    val q = if (email.contains("@")) "&Email=" + java.net.URLEncoder.encode(email, "UTF-8") + "&login_hint=" + java.net.URLEncoder.encode(email, "UTF-8") else ""
    web.loadUrl("https://accounts.google.com/ServiceLogin?service=youtube&hl=es&continue=https%3A%2F%2Fmusic.youtube.com%2F" + q)
  }

  /** Cuentas de Google que ya tiene el teléfono: se elige una y se intenta entrar a YouTube sin escribir nada. */
  private fun pickAccount() {
    try {
      val i = android.accounts.AccountManager.newChooseAccountIntent(null, null, arrayOf("com.google"), null, null, null, null)
      startActivityForResult(i, 21)
    } catch (_: Throwable) { normalLogin(mail) }
  }

  @Deprecated("Deprecated in Java")
  override fun onActivityResult(requestCode: Int, resultCode: Int, data: android.content.Intent?) {
    super.onActivityResult(requestCode, resultCode, data)
    if (requestCode == 21) {
      val name = data?.getStringExtra(android.accounts.AccountManager.KEY_ACCOUNT_NAME)
      val type = data?.getStringExtra(android.accounts.AccountManager.KEY_ACCOUNT_TYPE)
      if (resultCode == RESULT_OK && name != null && type != null) autoLogin(android.accounts.Account(name, type)) else normalLogin(mail)
    } else if (requestCode == 22) {
      val acc = pending
      if (resultCode == RESULT_OK && acc != null) autoLogin(acc, true) else normalLogin(pending?.name ?: mail)
    }
  }

  private var pending: android.accounts.Account? = null

  private fun autoLogin(acc: android.accounts.Account, retry: Boolean = false) {
    pending = acc
    try {
      val cont = java.net.URLEncoder.encode("https://music.youtube.com/", "UTF-8")
      android.accounts.AccountManager.get(this).getAuthToken(acc, "weblogin:service=youtube&continue=$cont", null, this, { fut ->
        try {
          val b = fut.result
          val intent = b.getParcelable<android.content.Intent>(android.accounts.AccountManager.KEY_INTENT)
          val tok = b.getString(android.accounts.AccountManager.KEY_AUTHTOKEN)
          runOnUiThread {
            if (tok != null && tok.startsWith("http")) web.loadUrl(tok)
            else if (intent != null && !retry) startActivityForResult(intent, 22)
            else normalLogin(acc.name)
          }
        } catch (_: Throwable) { runOnUiThread { normalLogin(acc.name) } }
      }, null)
    } catch (_: Throwable) { normalLogin(acc.name) }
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

  private var authStarted = false
  private var lastN = 0

  private fun finishWithCookies() {
    if (done) return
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
      lastN = n
      // Un solo inicio de sesión: YouTube ya quedó conectado; ahora la misma sesión de Google entra a la cuenta ONX
      val au = intent.getStringExtra("authUrl") ?: ""
      if (au.isNotEmpty() && !authStarted) { authStarted = true; web.loadUrl(au); return }
      done = true
      setResult(RESULT_OK, intent.putExtra("n", n))
    } else {
      done = true
      setResult(RESULT_CANCELED)
    }
    finish()
  }
}
