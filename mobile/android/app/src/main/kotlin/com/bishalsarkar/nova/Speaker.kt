package com.bishalsarkar.nova

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import java.util.Locale

private class Reply(val text: String, val language: String, val voice: String?)

class Speaker(private val context: Context, private val tell: (Map<String, Any?>) -> Unit) {
    private val main = Handler(Looper.getMainLooper())
    private var engine: TextToSpeech? = null
    private var ready = false
    private var next: Reply? = null
    private val asking = mutableListOf<() -> Unit>()
    private var last = 0

    fun speak(text: String, language: String, voice: String?) {
        next = Reply(text, language, voice)
        if (ready) play() else open()
    }

    fun voices(language: String, answer: (List<Map<String, Any?>>) -> Unit) {
        val look = { answer(installed(Locale.forLanguageTag(language))) }
        if (ready) return look()
        asking += look
        open()
    }

    private fun open() {
        if (engine != null) return
        engine = TextToSpeech(context.applicationContext) { status -> main.post { opened(status) } }
    }

    private fun installed(wanted: Locale): List<Map<String, Any?>> {
        val known = runCatching { engine?.voices }.getOrNull().orEmpty()
        return known.filterNotNull().filter { place(it.locale) == place(wanted) }.map {
            mapOf(
                "name" to it.name,
                "offline" to !it.isNetworkConnectionRequired,
                "installed" to (TextToSpeech.Engine.KEY_FEATURE_NOT_INSTALLED !in it.features.orEmpty()),
                "features" to it.features.orEmpty().toList(),
            )
        }
    }

    private fun place(locale: Locale?) = runCatching { locale?.isO3Language to locale?.isO3Country }.getOrNull()

    private fun answerWaiting() {
        val waiting = asking.toList()
        asking.clear()
        waiting.forEach { it() }
    }

    fun stop() {
        next = null
        last += 1
        if (ready) engine?.stop()
        report("quiet")
    }

    fun close() {
        next = null
        ready = false
        engine?.shutdown()
        engine = null
        answerWaiting()
    }

    private fun opened(status: Int) {
        val current = engine ?: return
        if (status != TextToSpeech.SUCCESS) {
            val wanted = next != null
            close()
            if (wanted) report("failed")
            return
        }
        ready = true
        current.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
            override fun onStart(utteranceId: String?) = finished(utteranceId, "speaking")

            override fun onDone(utteranceId: String?) = finished(utteranceId, "quiet")

            @Deprecated("Deprecated in Java")
            override fun onError(utteranceId: String?) = finished(utteranceId, "failed")
        })
        answerWaiting()
        play()
    }

    private fun play() {
        val current = engine ?: return
        val reply = next ?: return
        next = null
        val wanted = Locale.forLanguageTag(reply.language)
        if (current.setLanguage(wanted) < TextToSpeech.LANG_AVAILABLE) {
            report("language")
            return
        }
        if (reply.voice != null) current.voices?.firstOrNull { it.name == reply.voice }?.let(current::setVoice)
        last += 1
        val limit = TextToSpeech.getMaxSpeechInputLength() - 1
        if (current.speak(reply.text.take(limit), TextToSpeech.QUEUE_FLUSH, null, last.toString()) != TextToSpeech.SUCCESS) {
            report("failed")
        }
    }

    private fun finished(id: String?, kind: String) {
        main.post { if (id == last.toString()) report(kind) }
    }

    private fun report(kind: String) = tell(mapOf("on" to "voice", "kind" to kind))
}
