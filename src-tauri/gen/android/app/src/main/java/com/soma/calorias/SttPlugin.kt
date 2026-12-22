package com.soma.calorias

import android.app.Activity
import android.util.Base64
import android.os.SystemClock
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.k2fsa.sherpa.onnx.FeatureConfig
import com.k2fsa.sherpa.onnx.OfflineMoonshineModelConfig
import com.k2fsa.sherpa.onnx.OfflineModelConfig
import com.k2fsa.sherpa.onnx.OfflineRecognizer
import com.k2fsa.sherpa.onnx.OfflineRecognizerConfig
import com.k2fsa.sherpa.onnx.OfflineTransducerModelConfig
import com.k2fsa.sherpa.onnx.OfflineWhisperModelConfig
import java.io.File
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

/**
 * On-device inference with sherpa-onnx (official JVM/Android API, v2.0.4).
 * Models are downloaded by Rust; this plugin only loads and decodes audio.
 * All inference runs serially on one background thread (4 threads inside the
 * recognizer: the Galaxy A12's 8 Cortex-A55 without dotprod get erratic with 8).
 */
@TauriPlugin
class SttPlugin(private val activity: Activity) : Plugin(activity) {
  private val worker = Executors.newSingleThreadExecutor()
  private val cancelled = AtomicBoolean(false)
  private var recognizer: OfflineRecognizer? = null
  private var loadedKey: String? = null

  private fun runAsync(invoke: Invoke, block: () -> JSObject) {
    worker.execute {
      try {
        val result = block()
        activity.runOnUiThread { invoke.resolve(result) }
      } catch (e: Exception) {
        val message = e.message?.takeIf { it.isNotBlank() } ?: "No pude transcribir el audio."
        activity.runOnUiThread { invoke.reject(message) }
      }
    }
  }

  private fun releaseRecognizer() {
    try {
      recognizer?.release()
    } catch (_: Exception) {
    }
    recognizer = null
    loadedKey = null
  }

  private fun argString(invoke: Invoke, key: String): String {
    return try {
      invoke.getArgs().optString(key, "")
    } catch (_: Exception) {
      ""
    }
  }

  private fun buildConfig(modelDir: File, engineType: String): OfflineRecognizerConfig {
    val dir = modelDir.canonicalFile
    if (!dir.isDirectory) {
      throw IllegalStateException("El modelo de voz no está descargado.")
    }
    fun path(name: String): String = File(dir, name).path
    val modelConfig: OfflineModelConfig = when (engineType) {
      "moonshine" -> OfflineModelConfig.builder()
        .setMoonshine(
          OfflineMoonshineModelConfig.builder()
            .setEncoder(path("encoder_model.ort"))
            .setMergedDecoder(path("decoder_model_merged.ort"))
            .build()
        )
        .setTokens(path("tokens.txt"))
        .setNumThreads(4)
        .setDebug(false)
        .setProvider("cpu")
        .build()
      "whisper" -> OfflineModelConfig.builder()
        .setWhisper(
          OfflineWhisperModelConfig.builder()
            .setEncoder(path("small-encoder.int8.onnx"))
            .setDecoder(path("small-decoder.int8.onnx"))
            .setLanguage("es")
            .setTask("transcribe")
            .setTailPaddings(1000)
            .build()
        )
        .setTokens(path("small-tokens.txt"))
        .setNumThreads(4)
        .setDebug(false)
        .setProvider("cpu")
        .build()
      "transducer" -> OfflineModelConfig.builder()
        .setTransducer(
          OfflineTransducerModelConfig.builder()
            .setEncoder(path("encoder.int8.onnx"))
            .setDecoder(path("decoder.int8.onnx"))
            .setJoiner(path("joiner.int8.onnx"))
            .build()
        )
        .setTokens(path("tokens.txt"))
        .setNumThreads(4)
        .setDebug(false)
        .setProvider("cpu")
        .build()
      else -> throw IllegalArgumentException("Tipo de modelo de voz no compatible.")
    }
    val featureConfig = FeatureConfig.builder()
      .setSampleRate(16000)
      .setFeatureDim(80)
      .build()
    return OfflineRecognizerConfig.builder()
      .setFeatureConfig(featureConfig)
      .setOfflineModelConfig(modelConfig)
      .setDecodingMethod("greedy_search")
      .build()
  }

  @Command
  fun load(invoke: Invoke) {
    val modelDir = argString(invoke, "modelDir")
    val engineType = argString(invoke, "engineType")
    if (modelDir.isBlank() || modelDir.length > 512) {
      invoke.reject("Ruta del modelo de voz inválida.")
      return
    }
    if (engineType !in setOf("moonshine", "whisper", "transducer")) {
      invoke.reject("Tipo de modelo de voz no compatible.")
      return
    }
    runAsync(invoke) {
      val key = "$engineType|$modelDir"
      val result = JSObject()
      if (recognizer != null && loadedKey == key) {
        result.put("loadMs", 0L)
        return@runAsync result
      }
      releaseRecognizer()
      val config = buildConfig(File(modelDir), engineType)
      val started = SystemClock.elapsedRealtime()
      val created = OfflineRecognizer(config)
      recognizer = created
      loadedKey = key
      result.put("loadMs", SystemClock.elapsedRealtime() - started)
      result
    }
  }

  @Command
  fun transcribe(invoke: Invoke) {
    val pcmBase64 = argString(invoke, "pcmBase64")
    if (pcmBase64.isEmpty() || pcmBase64.length > 4 * 1024 * 1024) {
      invoke.reject("El audio es demasiado grande para dictarlo.")
      return
    }
    cancelled.set(false)
    runAsync(invoke) {
      if (cancelled.get()) throw IllegalStateException("Se canceló el dictado.")
      val pcm = try {
        Base64.decode(pcmBase64, Base64.DEFAULT)
      } catch (_: Exception) {
        throw IllegalStateException("No pude leer el audio.")
      }
      if (pcm.isEmpty() || pcm.size % 2 != 0) {
        throw IllegalStateException("No pude leer el audio.")
      }
      val samples = FloatArray(pcm.size / 2)
      for (i in samples.indices) {
        val lo = pcm[2 * i].toInt() and 0xFF
        val hi = pcm[2 * i + 1].toInt()
        val value = ((hi shl 8) or lo).toShort()
        samples[i] = value / 32768.0f
      }
      val rec = recognizer ?: throw IllegalStateException("No pude cargar el modelo de voz en el teléfono.")
      // shortcut: sherpa-onnx offline decode has no abort hook; cancel is checked before and after decode. Revisit if a JVM cancel API appears.
      val started = SystemClock.elapsedRealtime()
      val stream = rec.createStream()
      val text: String
      try {
        stream.acceptWaveform(samples, 16000)
        rec.decode(stream)
        text = rec.getResult(stream).text
      } finally {
        try {
          stream.release()
        } catch (_: Exception) {
        }
      }
      val decodeMs = SystemClock.elapsedRealtime() - started
      if (cancelled.get()) throw IllegalStateException("Se canceló el dictado.")
      val result = JSObject()
      result.put("text", text)
      result.put("loadMs", 0L)
      result.put("decodeMs", decodeMs)
      result
    }
  }

  @Command
  fun cancel(invoke: Invoke) {
    cancelled.set(true)
    invoke.resolve()
  }

  @Command
  fun unload(invoke: Invoke) {
    runAsync(invoke) {
      releaseRecognizer()
      JSObject()
    }
  }
}
