package com.bishalsarkar.nova

import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer

private const val EITHER = "auto"
private const val HINDI = "hi-IN"
private const val ENGLISH = "en-IN"

private val COMMON_WORDS = arrayListOf(
    "Nova", "Chrome", "YouTube", "WhatsApp", "Spotify", "Notepad", "VS Code", "File Explorer", "Task Manager",
    "Settings", "Downloads", "Desktop", "screenshot", "volume", "brightness", "mute", "Wi-Fi", "Bluetooth",
    "PC", "laptop", "lock", "shut down", "restart", "Gmail", "Google", "Instagram", "Excel", "Word",
)

class Listener(private val context: Context, private val tell: (Map<String, Any?>) -> Unit) {
    private var recognizer: SpeechRecognizer? = null

    fun available(): Boolean = SpeechRecognizer.isRecognitionAvailable(context)

    fun start(language: String): Boolean {
        cancel()
        if (!available()) return false
        listen(language, language == EITHER && Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
        return true
    }

    private fun listen(language: String, switching: Boolean) {
        val fresh = SpeechRecognizer.createSpeechRecognizer(context)
        recognizer = fresh
        fresh.setRecognitionListener(Hearing(fresh, language, switching))
        fresh.startListening(wanted(if (language == EITHER) HINDI else language, switching))
    }

    private fun wanted(language: String, switching: Boolean): Intent {
        val intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE, language)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE_PREFERENCE, language)
            .putExtra(RecognizerIntent.EXTRA_CALLING_PACKAGE, context.packageName)
            .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
            .putExtra(RecognizerIntent.EXTRA_MAX_RESULTS, 1)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent.putStringArrayListExtra(RecognizerIntent.EXTRA_BIASING_STRINGS, COMMON_WORDS)
        }
        if (switching && Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            val spoken = arrayListOf(HINDI, ENGLISH)
            intent
                .putExtra(RecognizerIntent.EXTRA_ENABLE_LANGUAGE_DETECTION, true)
                .putStringArrayListExtra(RecognizerIntent.EXTRA_LANGUAGE_DETECTION_ALLOWED_LANGUAGES, spoken)
                .putExtra(RecognizerIntent.EXTRA_ENABLE_LANGUAGE_SWITCH, RecognizerIntent.LANGUAGE_SWITCH_BALANCED)
                .putStringArrayListExtra(RecognizerIntent.EXTRA_LANGUAGE_SWITCH_ALLOWED_LANGUAGES, spoken)
        }
        return intent
    }

    fun finish() {
        recognizer?.stopListening()
    }

    fun cancel() {
        val old = recognizer ?: return
        recognizer = null
        runCatching { old.cancel() }
        runCatching { old.destroy() }
    }

    private inner class Hearing(
        private val source: SpeechRecognizer,
        private val language: String,
        private val switching: Boolean,
    ) : RecognitionListener {
        private fun report(kind: String, text: String? = null) {
            if (recognizer === source) tell(mapOf("on" to "speech", "kind" to kind, "text" to text))
        }

        private fun words(results: Bundle?): String? =
            results?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull()?.takeIf { it.isNotBlank() }

        override fun onReadyForSpeech(params: Bundle?) = report("ready")

        override fun onBeginningOfSpeech() = Unit

        override fun onRmsChanged(rmsdB: Float) {
            val level = ((rmsdB + 2f) / 12f).coerceIn(0f, 1f).toDouble()
            if (recognizer === source) tell(mapOf("on" to "speech", "kind" to "level", "level" to level))
        }

        override fun onBufferReceived(buffer: ByteArray?) = Unit

        override fun onEndOfSpeech() = report("ended")

        override fun onPartialResults(partialResults: Bundle?) {
            words(partialResults)?.let { report("partial", it) }
        }

        override fun onResults(results: Bundle?) {
            val heard = words(results)
            report(if (heard == null) "error" else "final", heard ?: "nothing")
            if (recognizer === source) cancel()
        }

        override fun onError(error: Int) {
            if (recognizer === source && switching && reason(error) == "language") {
                cancel()
                listen(language, false)
                return
            }
            report("error", reason(error))
            if (recognizer === source) cancel()
        }

        override fun onEvent(eventType: Int, params: Bundle?) = Unit
    }

    private fun reason(error: Int): String = when (error) {
        SpeechRecognizer.ERROR_NO_MATCH, SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> "nothing"
        SpeechRecognizer.ERROR_NETWORK, SpeechRecognizer.ERROR_NETWORK_TIMEOUT, SpeechRecognizer.ERROR_SERVER,
        SpeechRecognizer.ERROR_SERVER_DISCONNECTED -> "network"
        SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> "permission"
        SpeechRecognizer.ERROR_LANGUAGE_NOT_SUPPORTED, SpeechRecognizer.ERROR_LANGUAGE_UNAVAILABLE -> "language"
        SpeechRecognizer.ERROR_RECOGNIZER_BUSY, SpeechRecognizer.ERROR_TOO_MANY_REQUESTS -> "busy"
        SpeechRecognizer.ERROR_AUDIO -> "audio"
        else -> "other"
    }
}
