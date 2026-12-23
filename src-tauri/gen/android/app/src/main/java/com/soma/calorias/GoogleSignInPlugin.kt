package com.soma.calorias

import android.app.Activity
import android.content.Context
import android.util.Log
import androidx.credentials.CredentialManager
import androidx.credentials.CredentialManagerCallback
import androidx.credentials.GetCredentialRequest
import androidx.credentials.GetCredentialResponse
import androidx.credentials.exceptions.GetCredentialCancellationException
import androidx.credentials.exceptions.GetCredentialException
import androidx.credentials.exceptions.GetCredentialProviderConfigurationException
import androidx.credentials.exceptions.GetCredentialUnsupportedException
import androidx.credentials.exceptions.NoCredentialException
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.google.android.libraries.identity.googleid.GetSignInWithGoogleOption
import com.google.android.libraries.identity.googleid.GoogleIdTokenCredential
import com.google.android.libraries.identity.googleid.GoogleIdTokenParsingException
import java.util.concurrent.Executor
import java.util.concurrent.Executors

/**
 * S43(c): Google Sign-In through Credential Manager's
 * GetSignInWithGoogleOption. Rust generates the raw nonce, hashes it with
 * SHA-256 and passes only the hex hash here; the original nonce goes to
 * Supabase from Rust. The ID token is returned to Rust and never logged.
 */
@TauriPlugin
class GoogleSignInPlugin(private val activity: Activity) : Plugin(activity) {
  private val executor: Executor = Executors.newSingleThreadExecutor()

  private fun reject(invoke: Invoke, message: String, code: String) {
    activity.runOnUiThread { invoke.reject(message, code) }
  }

  private fun looksLikeNetwork(e: Throwable): Boolean {
    var current: Throwable? = e
    var depth = 0
    while (current != null && depth < 6) {
      val text = (current.message ?: "") + " " + current.javaClass.name
      val lowered = text.lowercase()
      if (lowered.contains("network") ||
        lowered.contains("timeout") ||
        lowered.contains("offline") ||
        lowered.contains("unavailable") ||
        lowered.contains("connection") ||
        lowered.contains("dns") ||
        lowered.contains("socket")
      ) {
        return true
      }
      current = current.cause
      depth += 1
    }
    return false
  }

  companion object {
    /**
     * Google reports a wrong OAuth setup (SHA-1, package name or consent
     * screen) as a cancellation, right after the person picks an account.
     */
    internal fun isRejectedByGoogle(message: String?): Boolean =
      message != null && message.contains("reauth", ignoreCase = true)
  }

  @Command
  fun signIn(invoke: Invoke) {
    try {
      val args = invoke.getArgs()
      val clientId = args.optString("clientId", "").trim()
      val hashedNonce = args.optString("hashedNonce", "").trim()
      if (clientId.isEmpty() || clientId.length > 512 || hashedNonce.isEmpty() || hashedNonce.length > 256) {
        invoke.reject("Solicitud de Google inválida.", "OTHER")
        return
      }
      activity.runOnUiThread {
        try {
          val option = GetSignInWithGoogleOption.Builder(clientId)
            .setNonce(hashedNonce)
            .build()
          val request = GetCredentialRequest.Builder()
            .addCredentialOption(option)
            .build()
          val manager = CredentialManager.create(activity as Context)
          manager.getCredentialAsync(
            activity,
            request,
            null,
            executor,
            object : CredentialManagerCallback<GetCredentialResponse, GetCredentialException> {
              override fun onResult(result: GetCredentialResponse) {
                try {
                  val credential = result.credential
                  if (credential.type != GoogleIdTokenCredential.TYPE_GOOGLE_ID_TOKEN_CREDENTIAL) {
                    reject(invoke, "No pude entrar con Google. Inténtalo de nuevo.", "OTHER")
                    return
                  }
                  val googleCredential = GoogleIdTokenCredential.createFrom(credential.data)
                  val idToken = googleCredential.idToken
                  if (idToken.isNullOrBlank()) {
                    reject(invoke, "No pude entrar con Google. Inténtalo de nuevo.", "OTHER")
                    return
                  }
                  val out = JSObject()
                  out.put("idToken", idToken)
                  activity.runOnUiThread { invoke.resolve(out) }
                } catch (_: GoogleIdTokenParsingException) {
                  reject(invoke, "No pude leer la respuesta de Google.", "OTHER")
                } catch (_: Exception) {
                  reject(invoke, "No pude entrar con Google. Inténtalo de nuevo.", "OTHER")
                }
              }

              override fun onError(e: GetCredentialException) {
                // Error type and text only: they never carry the token.
                Log.w("SomaGoogleSignIn", "${e.type}: ${e.message}")
                when (e) {
                  is GetCredentialCancellationException -> if (isRejectedByGoogle(e.message)) {
                    reject(invoke, "Google no reconoció esta app.", "NOT_RECOGNIZED")
                  } else {
                    reject(invoke, "Cancelaste el acceso con Google.", "CANCELLED")
                  }
                  is GetCredentialProviderConfigurationException,
                  is GetCredentialUnsupportedException,
                  is NoCredentialException -> reject(
                    invoke,
                    "No hay una cuenta de Google disponible o Play Services no responde en este teléfono.",
                    "NO_ACCOUNT",
                  )
                  else -> if (looksLikeNetwork(e)) {
                    reject(invoke, "No hay conexión para entrar con Google.", "NO_NETWORK")
                  } else {
                    reject(invoke, "No pude entrar con Google. Inténtalo de nuevo.", "OTHER")
                  }
                }
              }
            },
          )
        } catch (e: Exception) {
          if (looksLikeNetwork(e)) {
            reject(invoke, "No hay conexión para entrar con Google.", "NO_NETWORK")
          } else {
            reject(invoke, "No pude entrar con Google. Inténtalo de nuevo.", "OTHER")
          }
        }
      }
    } catch (_: Exception) {
      invoke.reject("No pude entrar con Google. Inténtalo de nuevo.", "OTHER")
    }
  }
}
