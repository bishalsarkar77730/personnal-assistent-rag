package com.bishalsarkar.nova

import android.Manifest
import android.app.Activity
import android.content.pm.PackageManager
import android.os.Build
import io.flutter.plugin.common.MethodChannel

class Permissions(private val activity: Activity) {
    private var waiting: Pair<String, MethodChannel.Result>? = null

    private fun permissionFor(name: String): String? = when (name) {
        "microphone" -> Manifest.permission.RECORD_AUDIO
        "network" -> if (Build.VERSION.SDK_INT >= 37) Manifest.permission.ACCESS_LOCAL_NETWORK else null
        else -> null
    }

    fun state(name: String): String {
        val permission = permissionFor(name) ?: return "granted"
        if (activity.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED) return "granted"
        return if (activity.shouldShowRequestPermissionRationale(permission)) "refused" else "blocked"
    }

    fun request(name: String, result: MethodChannel.Result) {
        val permission = permissionFor(name)
        if (permission == null || state(name) == "granted") {
            result.success("granted")
            return
        }
        waiting?.second?.success(state(name))
        waiting = name to result
        activity.requestPermissions(arrayOf(permission), REQUEST)
    }

    fun answered(code: Int) {
        if (code != REQUEST) return
        val (name, result) = waiting ?: return
        waiting = null
        result.success(state(name))
    }

    private companion object {
        const val REQUEST = 4760
    }
}
