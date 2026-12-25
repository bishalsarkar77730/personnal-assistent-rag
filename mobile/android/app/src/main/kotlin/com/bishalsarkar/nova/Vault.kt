package com.bishalsarkar.nova

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

class Vault(context: Context) {
    private val store = context.getSharedPreferences("nova", Context.MODE_PRIVATE)

    fun readPlain(name: String): String? = store.getString(name, null)

    fun writePlain(name: String, value: String?) {
        store.edit().apply { if (value == null) remove(name) else putString(name, value) }.apply()
    }

    fun readSecret(name: String): String? {
        val sealed = store.getString(name, null) ?: return null
        val parts = sealed.split(":")
        check(parts.size == 2) { "damaged" }
        val cipher = Cipher.getInstance(CIPHER)
        val iv = Base64.decode(parts[0], Base64.NO_WRAP)
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, iv))
        cipher.updateAAD(name.toByteArray())
        return String(cipher.doFinal(Base64.decode(parts[1], Base64.NO_WRAP)), Charsets.UTF_8)
    }

    fun writeSecret(name: String, value: String) {
        val cipher = Cipher.getInstance(CIPHER)
        cipher.init(Cipher.ENCRYPT_MODE, key())
        cipher.updateAAD(name.toByteArray())
        val body = Base64.encodeToString(cipher.doFinal(value.toByteArray(Charsets.UTF_8)), Base64.NO_WRAP)
        val iv = Base64.encodeToString(cipher.iv, Base64.NO_WRAP)
        check(store.edit().putString(name, "$iv:$body").commit()) { "not saved" }
    }

    fun eraseSecret(name: String) {
        store.edit().remove(name).commit()
        val keys = KeyStore.getInstance(PROVIDER).apply { load(null) }
        if (keys.containsAlias(ALIAS)) keys.deleteEntry(ALIAS)
    }

    private fun key(): SecretKey {
        val keys = KeyStore.getInstance(PROVIDER).apply { load(null) }
        (keys.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, PROVIDER)
        generator.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return generator.generateKey()
    }

    private companion object {
        const val PROVIDER = "AndroidKeyStore"
        const val ALIAS = "nova-link"
        const val CIPHER = "AES/GCM/NoPadding"
    }
}
