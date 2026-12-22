package com.soma.calorias

import android.app.Activity
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyInfo
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import android.util.Base64
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.security.GeneralSecurityException
import java.security.InvalidKeyException
import java.security.KeyFactory
import java.security.KeyStore
import java.security.UnrecoverableKeyException
import java.util.concurrent.Executors
import javax.crypto.AEADBadTagException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * S42: secrets are encrypted with AES-256-GCM using a non-exportable Android
 * Keystore key (StrongBox when the device declares it, otherwise TEE/software)
 * and stored in one atomically written file inside noBackupFilesDir.
 * No plaintext or key material is ever logged or returned to JavaScript.
 */
class VaultException(val code: String, message: String) : Exception(message)

class VaultStore(
  context: Context,
  private val alias: String = DEFAULT_ALIAS,
  private val file: File = File(context.noBackupFilesDir, DEFAULT_FILE),
) {
  private val context = context.applicationContext
  private val lock = Any()

  companion object {
    const val DEFAULT_ALIAS = "com.soma.calorias.vault.aes.v1"
    const val DEFAULT_FILE = "soma-vault.json"
    const val FORMAT_VERSION = 1

    const val UNAVAILABLE = "UNAVAILABLE"
    const val NOT_FOUND = "NOT_FOUND"
    const val PERMANENTLY_UNDECRYPTABLE = "PERMANENTLY_UNDECRYPTABLE"
    const val TEMPORARY = "TEMPORARY"

    private const val KEYSTORE = "AndroidKeyStore"
    private const val TRANSFORMATION = "AES/GCM/NoPadding"
  }

  private fun aad(name: String): ByteArray =
    "soma-vault:v$FORMAT_VERSION:$name".toByteArray(Charsets.UTF_8)

  private fun keyStore(): KeyStore {
    return try {
      KeyStore.getInstance(KEYSTORE).also { it.load(null) }
    } catch (_: Exception) {
      throw VaultException(UNAVAILABLE, "El almacén seguro no está disponible.")
    }
  }

  private fun loadExistingKey(ks: KeyStore): SecretKey? {
    return try {
      ks.getKey(alias, null) as? SecretKey
    } catch (_: UnrecoverableKeyException) {
      throw VaultException(
        PERMANENTLY_UNDECRYPTABLE,
        "La clave segura ya no se puede usar.",
      )
    } catch (_: KeyPermanentlyInvalidatedException) {
      throw VaultException(
        PERMANENTLY_UNDECRYPTABLE,
        "La clave segura fue invalidada.",
      )
    } catch (_: GeneralSecurityException) {
      throw VaultException(TEMPORARY, "No pude leer la clave segura.")
    }
  }

  private fun strongBoxDeclared(): Boolean {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) return false
    return context.packageManager.hasSystemFeature(PackageManager.FEATURE_STRONGBOX_KEYSTORE)
  }

  private fun generateWith(ks: KeyStore, strongBox: Boolean): SecretKey {
    val builder = KeyGenParameterSpec.Builder(
      alias,
      KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
    )
      .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
      .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
      .setKeySize(256)
      .setRandomizedEncryptionRequired(true)
    if (strongBox) {
      builder.setIsStrongBoxBacked(true)
    }
    val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
    generator.init(builder.build())
    return generator.generateKey() as SecretKey
  }

  private fun createKey(ks: KeyStore): SecretKey {
    if (strongBoxDeclared()) {
      try {
        return generateWith(ks, strongBox = true)
      } catch (_: Exception) {
        // StrongBox is optional: fall back to a normal hardware key on any failure.
        try {
          ks.deleteEntry(alias)
        } catch (_: Exception) {
        }
      }
    }
    return try {
      generateWith(ks, strongBox = false)
    } catch (_: Exception) {
      throw VaultException(UNAVAILABLE, "No pude crear la clave de cifrado.")
    }
  }

  private fun encrypt(key: SecretKey, name: String, value: String): JSONObject {
    try {
      val cipher = Cipher.getInstance(TRANSFORMATION)
      cipher.init(Cipher.ENCRYPT_MODE, key)
      cipher.updateAAD(aad(name))
      val iv = cipher.iv
      val encrypted = cipher.doFinal(value.toByteArray(Charsets.UTF_8))
      if (iv == null || iv.isEmpty()) {
        throw VaultException(TEMPORARY, "No pude cifrar el secreto.")
      }
      val entry = JSONObject()
      entry.put("iv", Base64.encodeToString(iv, Base64.NO_WRAP))
      entry.put("data", Base64.encodeToString(encrypted, Base64.NO_WRAP))
      return entry
    } catch (e: VaultException) {
      throw e
    } catch (_: KeyPermanentlyInvalidatedException) {
      throw VaultException(PERMANENTLY_UNDECRYPTABLE, "La clave segura fue invalidada.")
    } catch (_: InvalidKeyException) {
      throw VaultException(PERMANENTLY_UNDECRYPTABLE, "La clave segura no es válida.")
    } catch (_: GeneralSecurityException) {
      throw VaultException(TEMPORARY, "No pude cifrar el secreto.")
    }
  }

  private fun decrypt(key: SecretKey, name: String, entry: JSONObject): String {
    val iv: ByteArray
    val encrypted: ByteArray
    try {
      iv = Base64.decode(entry.optString("iv"), Base64.NO_WRAP)
      encrypted = Base64.decode(entry.optString("data"), Base64.NO_WRAP)
    } catch (_: Exception) {
      throw VaultException(PERMANENTLY_UNDECRYPTABLE, "La bóveda está dañada.")
    }
    if (iv.size < 12 || encrypted.isEmpty()) {
      throw VaultException(PERMANENTLY_UNDECRYPTABLE, "La bóveda está dañada.")
    }
    try {
      val cipher = Cipher.getInstance(TRANSFORMATION)
      cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, iv))
      cipher.updateAAD(aad(name))
      val plain = cipher.doFinal(encrypted)
      return String(plain, Charsets.UTF_8)
    } catch (_: AEADBadTagException) {
      throw VaultException(PERMANENTLY_UNDECRYPTABLE, "La bóveda está dañada.")
    } catch (_: KeyPermanentlyInvalidatedException) {
      throw VaultException(PERMANENTLY_UNDECRYPTABLE, "La clave segura fue invalidada.")
    } catch (_: InvalidKeyException) {
      throw VaultException(PERMANENTLY_UNDECRYPTABLE, "La clave segura no es válida.")
    } catch (_: IllegalArgumentException) {
      throw VaultException(PERMANENTLY_UNDECRYPTABLE, "La bóveda está dañada.")
    } catch (_: GeneralSecurityException) {
      throw VaultException(TEMPORARY, "No pude descifrar el secreto.")
    }
  }

  private fun readEntries(): JSONObject {
    if (!file.exists()) return JSONObject()
    val text = try {
      file.readText(Charsets.UTF_8)
    } catch (_: Exception) {
      throw VaultException(TEMPORARY, "No pude leer la bóveda.")
    }
    if (text.isBlank()) return JSONObject()
    try {
      val root = JSONObject(text)
      if (root.optInt("version", 0) != FORMAT_VERSION) {
        throw VaultException(PERMANENTLY_UNDECRYPTABLE, "La bóveda tiene un formato desconocido.")
      }
      return root.optJSONObject("entries") ?: JSONObject()
    } catch (e: VaultException) {
      throw e
    } catch (_: Exception) {
      throw VaultException(PERMANENTLY_UNDECRYPTABLE, "La bóveda está dañada.")
    }
  }

  private fun writeEntries(entries: JSONObject) {
    val root = JSONObject()
    root.put("version", FORMAT_VERSION)
    root.put("entries", entries)
    val bytes = root.toString().toByteArray(Charsets.UTF_8)
    val dir = file.parentFile ?: throw VaultException(TEMPORARY, "No pude preparar la bóveda.")
    if (!dir.exists() && !dir.mkdirs()) {
      throw VaultException(TEMPORARY, "No pude preparar la bóveda.")
    }
    val tmp = File(dir, file.name + ".tmp-" + System.nanoTime())
    try {
      FileOutputStream(tmp).use { out ->
        out.write(bytes)
        out.flush()
        out.fd.sync()
      }
      if (!tmp.renameTo(file)) {
        throw IllegalStateException("rename failed")
      }
      try {
        // Best effort: flush the directory entry after the atomic rename.
        FileOutputStream(dir).use { it.fd.sync() }
      } catch (_: Exception) {
      }
    } catch (e: VaultException) {
      tmp.delete()
      throw e
    } catch (_: Exception) {
      tmp.delete()
      throw VaultException(TEMPORARY, "No pude guardar la bóveda.")
    }
  }

  /**
   * Entries to modify. A file that can never be read again holds nothing worth
   * keeping, so writing starts over instead of blocking the user forever.
   * Temporary read failures still propagate and keep the file untouched.
   */
  private fun entriesForUpdate(): JSONObject {
    return try {
      readEntries()
    } catch (e: VaultException) {
      if (e.code != PERMANENTLY_UNDECRYPTABLE) throw e
      JSONObject()
    }
  }

  fun set(name: String, value: String) {
    synchronized(lock) {
      val ks = keyStore()
      val entries = entriesForUpdate()
      var key = try {
        loadExistingKey(ks)
      } catch (e: VaultException) {
        if (e.code != PERMANENTLY_UNDECRYPTABLE) throw e
        null
      }
      var regenerated = false
      if (key == null) {
        key = createKey(ks)
        regenerated = true
      }
      val encrypted = try {
        encrypt(key, name, value)
      } catch (e: VaultException) {
        if (e.code == PERMANENTLY_UNDECRYPTABLE && !regenerated) {
          try {
            ks.deleteEntry(alias)
          } catch (_: Exception) {
          }
          key = createKey(ks)
          encrypt(key, name, value)
        } else {
          throw e
        }
      }
      entries.put(name, encrypted)
      writeEntries(entries)
    }
  }

  fun get(name: String): String {
    synchronized(lock) {
      val entries = readEntries()
      val entry = entries.optJSONObject(name)
        ?: throw VaultException(NOT_FOUND, "No hay ningún secreto guardado.")
      val ks = keyStore()
      val key = loadExistingKey(ks)
        ?: throw VaultException(PERMANENTLY_UNDECRYPTABLE, "Falta la clave segura.")
      return decrypt(key, name, entry)
    }
  }

  fun delete(name: String) {
    synchronized(lock) {
      val damaged = try {
        readEntries()
        false
      } catch (e: VaultException) {
        if (e.code != PERMANENTLY_UNDECRYPTABLE) throw e
        true
      }
      if (damaged) {
        writeEntries(JSONObject())
        return
      }
      val entries = readEntries()
      if (!entries.has(name)) return
      entries.remove(name)
      writeEntries(entries)
    }
  }

  fun exists(name: String): Boolean {
    synchronized(lock) {
      val entries = readEntries()
      if (!entries.has(name)) return false
      val ks = keyStore()
      loadExistingKey(ks)
        ?: throw VaultException(PERMANENTLY_UNDECRYPTABLE, "Falta la clave segura.")
      return true
    }
  }

  fun securityLevel(): String {
    synchronized(lock) {
      val ks = keyStore()
      val key = loadExistingKey(ks) ?: return "none"
      return try {
        val info = KeyFactory.getInstance(key.algorithm, KEYSTORE)
          .getKeySpec(key, KeyInfo::class.java) as KeyInfo
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
          when (info.securityLevel) {
            KeyProperties.SECURITY_LEVEL_STRONGBOX -> "strongbox"
            KeyProperties.SECURITY_LEVEL_TRUSTED_ENVIRONMENT -> "tee"
            KeyProperties.SECURITY_LEVEL_SOFTWARE -> "software"
            else -> "unknown"
          }
        } else {
          @Suppress("DEPRECATION")
          if (info.isInsideSecureHardware) "tee" else "software"
        }
      } catch (_: Exception) {
        "unknown"
      }
    }
  }
}

@TauriPlugin
class VaultPlugin(private val activity: Activity) : Plugin(activity) {
  private val store = VaultStore(activity.applicationContext)
  private val executor = Executors.newSingleThreadExecutor()

  private fun argString(invoke: Invoke, key: String): String {
    return try {
      invoke.getArgs().optString(key, "")
    } catch (_: Exception) {
      ""
    }
  }

  private fun validName(raw: String): String? {
    val name = raw.trim()
    if (name.isEmpty() || name.length > 128 || !name.matches(Regex("^[A-Za-z0-9._:-]+$"))) {
      return null
    }
    return name
  }

  private fun run(invoke: Invoke, block: () -> JSObject?) {
    executor.execute {
      try {
        val result = block()
        activity.runOnUiThread {
          if (result == null) invoke.resolve() else invoke.resolve(result)
        }
      } catch (e: VaultException) {
        val message = e.message ?: "No pude acceder a la bóveda."
        activity.runOnUiThread { invoke.reject(message, e.code) }
      } catch (_: Exception) {
        activity.runOnUiThread {
          invoke.reject("No pude acceder a la bóveda.", VaultStore.TEMPORARY)
        }
      }
    }
  }

  @Command
  fun setSecret(invoke: Invoke) {
    val name = validName(argString(invoke, "name"))
    if (name == null) {
      invoke.reject("Nombre de secreto inválido.", VaultStore.TEMPORARY)
      return
    }
    val value = argString(invoke, "value")
    if (value.isEmpty() || value.length > 8192) {
      invoke.reject("Secreto inválido.", VaultStore.TEMPORARY)
      return
    }
    run(invoke) {
      store.set(name, value)
      null
    }
  }

  @Command
  fun getSecret(invoke: Invoke) {
    val name = validName(argString(invoke, "name"))
    if (name == null) {
      invoke.reject("Nombre de secreto inválido.", VaultStore.TEMPORARY)
      return
    }
    run(invoke) {
      val out = JSObject()
      out.put("value", store.get(name))
      out
    }
  }

  @Command
  fun deleteSecret(invoke: Invoke) {
    val name = validName(argString(invoke, "name"))
    if (name == null) {
      invoke.reject("Nombre de secreto inválido.", VaultStore.TEMPORARY)
      return
    }
    run(invoke) {
      store.delete(name)
      null
    }
  }

  @Command
  fun existsSecret(invoke: Invoke) {
    val name = validName(argString(invoke, "name"))
    if (name == null) {
      invoke.reject("Nombre de secreto inválido.", VaultStore.TEMPORARY)
      return
    }
    run(invoke) {
      val out = JSObject()
      out.put("exists", store.exists(name))
      out
    }
  }

  @Command
  fun vaultInfo(invoke: Invoke) {
    run(invoke) {
      val out = JSObject()
      out.put("securityLevel", store.securityLevel())
      out.put("version", VaultStore.FORMAT_VERSION)
      out
    }
  }
}
