package com.bishalsarkar.nova

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Handler
import android.os.Looper
import java.net.Inet4Address
import java.net.NetworkInterface

class Networks(context: Context, private val changed: (Boolean) -> Unit) {
    private val manager = context.getSystemService(ConnectivityManager::class.java)
    private val main = Handler(Looper.getMainLooper())
    private val local = linkedSetOf<Network>()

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
            .removeCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN)
            .build()
        runCatching { manager.registerNetworkCallback(request, watcher) }
    }

    fun useLocal(wanted: Boolean): Boolean {
        val network = if (wanted) local.lastOrNull() else null
        manager.bindProcessToNetwork(network)
        return network != null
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
        manager.bindProcessToNetwork(null)
    }
}
