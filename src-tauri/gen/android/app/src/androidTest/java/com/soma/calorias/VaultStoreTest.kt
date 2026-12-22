package com.soma.calorias

import android.content.Context
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.security.KeyStore
import java.util.UUID
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

@RunWith(AndroidJUnit4::class)
class VaultStoreTest {
  private lateinit var context: Context
  private lateinit var alias: String
  private lateinit var file: File
  private lateinit var store: VaultStore

  @Before
  fun setUp() {
    context = InstrumentationRegistry.getInstrumentation().targetContext
    val suffix = UUID.randomUUID().toString()
    alias = "com.soma.test.vault.$suffix"
    file = File(context.noBackupFilesDir, "vault-test-$suffix.json")
    store = VaultStore(context, alias, file)
  }

  @After
  fun tearDown() {
    try {
      file.delete()
      file.parentFile?.listFiles()?.forEach { candidate ->
        if (candidate.name.startsWith(file.name + ".tmp-")) {
          candidate.delete()
        }
      }
      val ks = KeyStore.getInstance("AndroidKeyStore").also { it.load(null) }
      if (ks.containsAlias(alias)) {
        ks.deleteEntry(alias)
      }
    } catch (_: Exception) {
    }
  }

  private fun expectError(code: String, block: () -> Unit) {
    try {
      block()
      fail("expected VaultException $code")
    } catch (e: VaultException) {
      assertEquals(code, e.code)
    }
  }

  @Test
  fun roundTripAndFileHasNoPlaintext() {
    store.set("api_key", "AIza-round-trip-secret-123456")
    assertTrue(store.exists("api_key"))
    assertEquals("AIza-round-trip-secret-123456", store.get("api_key"))
    assertTrue(file.exists())
    assertTrue(file.parentFile!!.absolutePath == context.noBackupFilesDir.absolutePath)
    val raw = file.readBytes()
    val planted = "AIza-round-trip-secret-123456".toByteArray()
    val containsPlain = raw.size >= planted.size &&
      (0..raw.size - planted.size).any { start ->
        planted.indices.all { offset -> raw[start + offset] == planted[offset] }
      }
    assertFalse("vault file must not contain plaintext", containsPlain)
    store.delete("api_key")
    assertFalse(store.exists("api_key"))
    expectError(VaultStore.NOT_FOUND) { store.get("api_key") }
  }

  @Test
  fun tamperingIsPermanentlyUndecryptable() {
    store.set("api_key", "AIza-tamper-secret")
    val root = JSONObject(file.readText())
    val entry = root.getJSONObject("entries").getJSONObject("api_key")
    val data = entry.getString("data")
    val flipped = if (data[0] == 'A') "B" + data.substring(1) else "A" + data.substring(1)
    entry.put("data", flipped)
    file.writeText(root.toString())

    expectError(VaultStore.PERMANENTLY_UNDECRYPTABLE) { store.get("api_key") }
    // A permanent decrypt failure must not silently delete the stored blob.
    assertTrue(file.exists())
  }

  @Test
  fun swappedBlobsBetweenNamesFailAadCheck() {
    store.set("api_key", "gemini-secret")
    store.set("api_key_openai", "openai-secret")
    val root = JSONObject(file.readText())
    val entries = root.getJSONObject("entries")
    val gemini = entries.getJSONObject("api_key")
    val openai = entries.getJSONObject("api_key_openai")
    entries.put("api_key", openai)
    entries.put("api_key_openai", gemini)
    file.writeText(root.toString())

    expectError(VaultStore.PERMANENTLY_UNDECRYPTABLE) { store.get("api_key") }
    expectError(VaultStore.PERMANENTLY_UNDECRYPTABLE) { store.get("api_key_openai") }
  }

  @Test
  fun missingKeystoreKeyIsPermanentlyUndecryptableAndNewSetRecovers() {
    store.set("api_key", "AIza-key-before-loss")
    val ks = KeyStore.getInstance("AndroidKeyStore").also { it.load(null) }
    ks.deleteEntry(alias)

    expectError(VaultStore.PERMANENTLY_UNDECRYPTABLE) { store.get("api_key") }
    expectError(VaultStore.PERMANENTLY_UNDECRYPTABLE) { store.exists("api_key") }

    // Writing a new key regenerates the Keystore key and recovers that entry.
    store.set("api_key", "AIza-key-after-loss")
    assertEquals("AIza-key-after-loss", store.get("api_key"))
  }

  @Test
  fun damagedFileNeverBlocksWritingOrDeletingAgain() {
    for (damage in listOf("not json", "{\"version\":99,\"entries\":{}}")) {
      file.writeText(damage)
      expectError(VaultStore.PERMANENTLY_UNDECRYPTABLE) { store.get("api_key") }
      store.set("api_key", "AIza-after-damage")
      assertEquals("AIza-after-damage", store.get("api_key"))

      file.writeText(damage)
      store.delete("api_key")
      assertFalse(store.exists("api_key"))
    }
  }

  @Test
  fun concurrentWritesAreSerializedAndAllReadable() {
    val pool = Executors.newFixedThreadPool(4)
    val start = CountDownLatch(1)
    val names = (0 until 40).map { "secret-$it" to "value-$it" }
    val futures = names.map { (name, value) ->
      pool.submit {
        start.await()
        store.set(name, value)
        assertTrue(store.exists(name))
      }
    }
    start.countDown()
    futures.forEach { it.get(30, TimeUnit.SECONDS) }
    pool.shutdown()
    assertTrue(pool.awaitTermination(30, TimeUnit.SECONDS))
    for ((name, value) in names) {
      assertEquals(value, store.get(name))
    }
  }

  @Test
  fun securityLevelReportsDiagnosticWithoutSecret() {
    store.set("api_key", "AIza-diagnostic-secret")
    val level = store.securityLevel()
    assertTrue(
      "unexpected security level: $level",
      level == "strongbox" || level == "tee" || level == "software" || level == "unknown",
    )
    assertFalse(level.contains("AIza-diagnostic-secret"))
  }
}
