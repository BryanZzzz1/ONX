package com.onx.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.drawable.Icon
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.webkit.WebView
import java.net.URL

/** Puente entre el servicio y la página web (la que realmente reproduce el audio). */
object MediaBus {
  @Volatile var web: WebView? = null
  fun send(action: String) {
    val w = web ?: return
    w.post { w.evaluateJavascript("window.onxMedia && window.onxMedia('$action')", null) }
  }
}

/**
 * Servicio en primer plano: mantiene viva la app con la pantalla apagada, muestra la notificación
 * con los controles (anterior / pausa / siguiente) y conecta los botones del auricular y la pantalla de bloqueo.
 */
class PlaybackService : Service() {
  private var session: MediaSession? = null
  private var wake: PowerManager.WakeLock? = null
  private var title = ""
  private var artist = ""
  private var playing = false
  private var art: Bitmap? = null
  private var artUrl = ""
  private var started = false

  override fun onBind(i: Intent?): IBinder? = null

  override fun onCreate() {
    super.onCreate()
    inst = this
    val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    if (Build.VERSION.SDK_INT >= 26) nm.createNotificationChannel(NotificationChannel(CH, "Reproducción", NotificationManager.IMPORTANCE_LOW).apply { setShowBadge(false) })
    session = MediaSession(this, "ONX").apply {
      setCallback(object : MediaSession.Callback() {
        override fun onPlay() = MediaBus.send("play")
        override fun onPause() = MediaBus.send("pause")
        override fun onSkipToNext() = MediaBus.send("next")
        override fun onSkipToPrevious() = MediaBus.send("prev")
        override fun onSeekTo(pos: Long) = MediaBus.send("seek:" + pos / 1000)
      })
      isActive = true
    }
    wake = (getSystemService(Context.POWER_SERVICE) as PowerManager).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "onx:playback").apply { setReferenceCounted(false) }
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    when (intent?.action) {
      "play", "pause", "next", "prev" -> { MediaBus.send(intent.action!!); return START_STICKY }
      "stop" -> { MediaBus.send("pause"); stopSelfClean(); return START_NOT_STICKY }
    }
    if (intent != null) {
      title = intent.getStringExtra("title") ?: title
      artist = intent.getStringExtra("artist") ?: artist
      playing = intent.getBooleanExtra("playing", playing)
      val u = intent.getStringExtra("art") ?: ""
      if (u != artUrl) { artUrl = u; art = null; if (u.startsWith("http")) loadArt(u) }
    }
    refresh()
    return START_STICKY
  }

  private fun loadArt(u: String) {
    Thread {
      try {
        val b = BitmapFactory.decodeStream(URL(u).openStream())
        if (b != null && u == artUrl) { art = b; refresh() }
      } catch (_: Throwable) {}
    }.start()
  }

  private fun pi(action: String, code: Int): PendingIntent =
    PendingIntent.getService(this, code, Intent(this, PlaybackService::class.java).setAction(action), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)

  private fun refresh() {
    val s = session ?: return
    pushSession()

    val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE)
    val b = if (Build.VERSION.SDK_INT >= 26) Notification.Builder(this, CH) else Notification.Builder(this)
    b.setSmallIcon(R.drawable.ic_stat_onx)
      .setContentTitle(title.ifEmpty { "ONX" }).setContentText(artist)
      .setContentIntent(open).setOngoing(playing).setShowWhen(false).setVisibility(Notification.VISIBILITY_PUBLIC)
    art?.let { b.setLargeIcon(it) }
    b.addAction(Notification.Action.Builder(Icon.createWithResource(this, android.R.drawable.ic_media_previous), "Anterior", pi("prev", 1)).build())
    b.addAction(Notification.Action.Builder(Icon.createWithResource(this, if (playing) android.R.drawable.ic_media_pause else android.R.drawable.ic_media_play), if (playing) "Pausa" else "Reproducir", pi(if (playing) "pause" else "play", 2)).build())
    b.addAction(Notification.Action.Builder(Icon.createWithResource(this, android.R.drawable.ic_media_next), "Siguiente", pi("next", 3)).build())
    b.setStyle(Notification.MediaStyle().setMediaSession(s.sessionToken).setShowActionsInCompactView(0, 1, 2))
    val n = b.build()
    if (!started) {
      if (Build.VERSION.SDK_INT >= 29) startForeground(ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK) else startForeground(ID, n)
      started = true
    } else (getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager).notify(ID, n)
    wake?.let { if (playing) { if (!it.isHeld) it.acquire(6 * 60 * 60 * 1000L) } else if (it.isHeld) it.release() }
  }

  /** Metadatos y estado de la sesión, con duración y posición: la pantalla de bloqueo y la notificación dibujan la barra de tiempo
   *  y la hacen avanzar solas mientras suena (la página solo avisa cuando cambia algo: pausa, salto, otra canción). */
  private fun pushSession() {
    val s = session ?: return
    s.setMetadata(MediaMetadata.Builder().putString(MediaMetadata.METADATA_KEY_TITLE, title).putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
      .apply { if (durMs > 0) putLong(MediaMetadata.METADATA_KEY_DURATION, durMs); art?.let { putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, it) } }.build())
    s.setPlaybackState(PlaybackState.Builder()
      .setActions(PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_SKIP_TO_NEXT or PlaybackState.ACTION_SKIP_TO_PREVIOUS or PlaybackState.ACTION_SEEK_TO)
      .setState(if (playing) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED, if (durMs > 0) posMs else PlaybackState.PLAYBACK_POSITION_UNKNOWN, 1f).build())
  }

  private fun stopSelfClean() {
    wake?.let { if (it.isHeld) it.release() }
    stopForeground(STOP_FOREGROUND_REMOVE); started = false
    stopSelf()
  }

  override fun onTaskRemoved(rootIntent: Intent?) { /* sigue sonando aunque quites la app de recientes */ }

  override fun onDestroy() {
    if (inst === this) inst = null
    wake?.let { if (it.isHeld) it.release() }
    session?.release(); session = null
    super.onDestroy()
  }

  companion object {
    const val CH = "onx_playback"; const val ID = 4107
    @Volatile var inst: PlaybackService? = null
    @Volatile var posMs = 0L
    @Volatile var durMs = 0L
    /** La página avisa la posición y la duración (en milisegundos). Se guarda aunque el servicio aún no haya arrancado. */
    fun setPos(pos: Long, dur: Long) {
      posMs = pos.coerceAtLeast(0); durMs = dur.coerceAtLeast(0)
      inst?.let { Handler(Looper.getMainLooper()).post { it.pushSession() } }
    }
  }
}
