// Friday for Android
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

package com.dhruvchawla.friday.data

import android.content.Context
import android.content.SharedPreferences
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import com.dhruvchawla.friday.link.FridayClient
import com.dhruvchawla.friday.link.SealedText
import com.dhruvchawla.friday.link.Seen
import com.dhruvchawla.friday.link.ServerAddress
import com.dhruvchawla.friday.link.Token
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.security.ProviderException
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * The saved connection: address, token (encrypted) and what the user has seen.
 * One instance per process, so the screen and the background check never write
 * over each other.
 */
class Link(private val context: Context) {
    private val prefs: SharedPreferences = context.getSharedPreferences("friday", Context.MODE_PRIVATE)

    val address: ServerAddress? get() = prefs.getString(ADDRESS, null)?.let(ServerAddress::parse)

    /** `null` when nothing is saved, or the Keystore key is gone. */
    @Synchronized
    fun client(): FridayClient? {
        val address = address ?: return null
        val sealed = prefs.getString(TOKEN, null) ?: return null
        val token = try {
            key()?.let { SealedText.open(it, sealed) }?.let(Token::parse)
        } catch (_: GeneralSecurityException) {
            null
        } catch (_: ProviderException) {
            null
        }
        return token?.let { client(address, it) }
    }

    fun client(address: ServerAddress, token: Token) = FridayClient(address, token, TailnetOpener(context))

    @Synchronized
    fun save(address: ServerAddress, token: Token) {
        val sealed = SealedText.seal(key() ?: newKey(), token.secret)
        prefs.edit().clear().putString(ADDRESS, address.toString()).putString(TOKEN, sealed).apply()
    }

    /** Forgets the token and its key. */
    @Synchronized
    fun forget() {
        prefs.edit().clear().apply()
        keyStore().deleteEntry(KEY)
    }

    var seen: Seen?
        @Synchronized get() {
            val asks = prefs.getStringSet(SEEN_ASKS, null) ?: return null
            return Seen(asks.toSet(), prefs.getStringSet(SEEN_FAILURES, null).orEmpty().toSet())
        }
        @Synchronized set(value) {
            // A check that ends after "Forget" must not leave anything behind.
            if (value == null || address == null) return
            prefs.edit()
                .putStringSet(SEEN_ASKS, value.asks)
                .putStringSet(SEEN_FAILURES, value.failures)
                .apply()
        }

    private fun keyStore() = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }

    private fun key() = keyStore().getKey(KEY, null) as? SecretKey

    /** Usable while the phone is locked, because the background check needs it then. */
    private fun newKey(): SecretKey {
        val spec = KeyGenParameterSpec.Builder(KEY, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, ANDROID_KEYSTORE)
            .apply { init(spec) }
            .generateKey()
    }

    private companion object {
        const val ANDROID_KEYSTORE = "AndroidKeyStore"
        const val KEY = "friday-token"
        const val ADDRESS = "address"
        const val TOKEN = "token"
        const val SEEN_ASKS = "seen-asks"
        const val SEEN_FAILURES = "seen-failures"
    }
}
