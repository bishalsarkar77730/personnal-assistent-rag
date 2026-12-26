package com.bishalsarkar.nova

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.view.WindowManager
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel

class Bridge(private val activity: Activity, messenger: BinaryMessenger) {
    private val channel = MethodChannel(messenger, "nova/phone")
    private val vault = Vault(activity)
    private val networks = Networks(activity) { tell(mapOf("on" to "network", "available" to it)) }
    private val listener = Listener(activity, ::tell)
    private val speaker = Speaker(activity, ::tell)
    val permissions = Permissions(activity)

    init {
        channel.setMethodCallHandler { call, result ->
            runCatching { handle(call, result) }
                .onFailure { result.error("failed", it.javaClass.simpleName, null) }
        }
    }

    fun close() {
        channel.setMethodCallHandler(null)
        listener.cancel()
        speaker.close()
        networks.close()
    }

    private fun tell(event: Map<String, Any?>) = channel.invokeMethod("event", event)

    private fun handle(call: MethodCall, result: MethodChannel.Result) {
        val name = call.argument<String>("name").orEmpty()
        when (call.method) {
            "readPlain" -> result.success(vault.readPlain(name))
            "writePlain" -> result.success(vault.writePlain(name, call.argument("value")).let { null })
            "readSecret" -> result.success(vault.readSecret(name))
            "writeSecret" -> result.success(vault.writeSecret(name, call.argument<String>("value").orEmpty()).let { null })
            "eraseSecret" -> result.success(vault.eraseSecret(name).let { null })
            "permission" -> result.success(permissions.state(name))
            "askPermission" -> permissions.request(name, result)
            "openSettings" -> result.success(open(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", activity.packageName, null))))
            "openWifi" -> result.success(open(Intent(Settings.ACTION_WIFI_SETTINGS)))
            "openLink" -> result.success(openLink(call.argument<String>("url").orEmpty()))
            "useLocal" -> result.success(networks.useLocal(call.argument<Boolean>("wanted") == true))
            "stayLit" -> result.success(stayLit(call.argument<Boolean>("wanted") == true).let { null })
            "broadcasts" -> result.success(networks.broadcasts())
            "deviceName" -> result.success(deviceName())
            "canListen" -> result.success(listener.available())
            "listen" -> result.success(listener.start(call.argument<String>("language") ?: "en-IN"))
            "finishListening" -> result.success(listener.finish().let { null })
            "cancelListening" -> result.success(listener.cancel().let { null })
            "speak" -> result.success(speaker.speak(call.argument<String>("text").orEmpty(), call.argument<String>("language") ?: "en-IN", call.argument<String>("voice")).let { null })
            "voices" -> speaker.voices(call.argument<String>("language") ?: "en-IN", result::success)
            "stopSpeaking" -> result.success(speaker.stop().let { null })
            else -> result.notImplemented()
        }
    }

    private fun stayLit(wanted: Boolean) {
        val flag = WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
        if (wanted) activity.window.addFlags(flag) else activity.window.clearFlags(flag)
    }

    private fun open(intent: Intent): Boolean = runCatching { activity.startActivity(intent) }.isSuccess

    private fun openLink(url: String): Boolean {
        val target = Uri.parse(url)
        if (target.scheme?.lowercase() !in setOf("http", "https")) return false
        return open(Intent(Intent.ACTION_VIEW, target).addCategory(Intent.CATEGORY_BROWSABLE))
    }

    private fun deviceName(): String {
        val chosen = runCatching { Settings.Global.getString(activity.contentResolver, Settings.Global.DEVICE_NAME) }.getOrNull()
        return chosen?.takeIf { it.isNotBlank() } ?: "${Build.MANUFACTURER} ${Build.MODEL}"
    }
}
