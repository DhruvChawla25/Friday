// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday.data

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import com.dhruvchawla.friday.link.Opener
import com.dhruvchawla.friday.link.ServerAddress
import com.dhruvchawla.friday.link.TailscaleOffException
import java.net.HttpURLConnection
import java.net.Proxy
import java.net.URL

/**
 * Connects through Tailscale or not at all. With Tailscale off, an address in
 * 100.64.0.0/10 belongs to whoever runs the network (mobile carriers use the
 * same range), and the token would go to them unencrypted.
 */
class TailnetOpener(context: Context) : Opener {
    private val connectivity = context.getSystemService(ConnectivityManager::class.java)

    override fun open(url: URL): HttpURLConnection {
        val network = connectivity.activeNetwork ?: throw TailscaleOffException()
        val isVpn = connectivity.getNetworkCapabilities(network)
            ?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true
        val addresses = connectivity.getLinkProperties(network)?.linkAddresses.orEmpty()
        if (!isVpn || addresses.none { ServerAddress.isTailnet(it.address.hostAddress.orEmpty()) }) {
            throw TailscaleOffException()
        }
        // Bound to that network, and past any proxy the Wi-Fi asks for.
        return network.openConnection(url, Proxy.NO_PROXY) as HttpURLConnection
    }
}
