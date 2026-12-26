package com.bishalsarkar.nova

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import java.net.DatagramSocket
import java.net.Inet4Address
import java.net.NetworkInterface

class Networks(context: Context, private val changed: (Boolean) -> Unit) {
    private val manager = context.getSystemService(ConnectivityManager::class.java)
    private val main = Handler(Looper.getMainLooper())
    private val local = linkedSetOf<Network>()

    @Suppress("DEPRECATION")
    private val awake = runCatching {
        val mode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) WifiManager.WIFI_MODE_FULL_LOW_LATENCY else WifiManager.WIFI_MODE_FULL_HIGH_PERF
        context.applicationContext.getSystemService(WifiManager::class.java).createWifiLock(mode, "nova").apply { setReferenceCounted(false) }
    }.getOrNull()

    private val watcher = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) {
            main.post {
                local.add(network)
                changed(true)
            }
        }

        override fun onLost(network: Network) {
            main.post {
                local.remove(network)
                if (manager.boundNetworkForProcess == network) manager.bindProcessToNetwork(null)
                changed(local.isNotEmpty())
            }
        }
    }

    init {
        val request = NetworkRequest.Builder()
            .addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
            .addTransportType(NetworkCapabilities.TRANSPORT_ETHERNET)
            .build()
        runCatching { manager.registerNetworkCallback(request, watcher) }
        main.postDelayed({ if (local.isEmpty()) changed(false) }, 700)
    }

    private fun mayUse(network: Network) = runCatching { DatagramSocket().use(network::bindSocket) }.isSuccess

    fun useLocal(wanted: Boolean): Boolean {
        val network = if (wanted) local.lastOrNull(::mayUse) else null
        manager.bindProcessToNetwork(network)
        keepAwake(local.isNotEmpty())
        return network != null
    }

    private fun keepAwake(wanted: Boolean) {
        runCatching { if (wanted) awake?.acquire() else awake?.release() }
    }

    fun broadcasts(): List<String> = runCatching {
        NetworkInterface.getNetworkInterfaces().toList()
            .filter { it.isUp && !it.isLoopback }
            .flatMap { it.interfaceAddresses }
            .filter { it.address is Inet4Address }
            .mapNotNull { it.broadcast?.hostAddress }
            .distinct()
    }.getOrDefault(emptyList())

    fun close() {
        runCatching { manager.unregisterNetworkCallback(watcher) }
        keepAwake(false)
        manager.bindProcessToNetwork(null)
    }
}
