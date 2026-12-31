package app.lexledger.android

import android.media.MediaPlayer
import androidx.lifecycle.viewModelScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.util.UUID

@Composable
internal fun rememberPronunciation(
    vm: LedgerViewModel,
    bookId: String,
    wordId: String?,
    turn: Any?
): (String) -> Unit {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current.applicationContext
    val connection = remember(context) { DeviceConnection(context) }
    val audioId = connection.audioId
    val audioDirectory = connection.audioDirectory
    val controller = remember(vm, bookId, connection, audioId, audioDirectory, scope) {
        PronunciationController(
            scope,
            connection,
            audioId,
            audioDirectory,
            bookId,
            vm::call
        ) { args ->
            vm.call("pronunciation", args)
        }
    }

    DisposableEffect(controller) {
        onDispose {
            controller.stop()
            controller.lastOwner?.let { owner ->
                vm.viewModelScope.launch {
                    try {
                        vm.call("stop_pronunciation", JSONObject().put("owner", owner))
                    } catch (e: CancellationException) {
                        throw e
                    } catch (_: Throwable) {
                    }
                }
            }
        }
    }

    LaunchedEffect(controller, wordId, turn) {
        if (wordId != null) {
            controller.play(wordId)
        } else {
            controller.stop()
        }
    }

    return remember(controller) { { id: String -> controller.play(id) } }
}

private class PronunciationController(
    private val scope: CoroutineScope,
    private val connection: DeviceConnection,
    private val audioId: String,
    private val audioDirectory: String,
    private val bookId: String,
    private val request: suspend (String,JSONObject) -> JSONObject,
    private val call: suspend (JSONObject) -> JSONObject
) {
    private var player: MediaPlayer? = null
    private var pending: Job? = null
    private var generation: Long = 0L
    var lastOwner: String? = null
        private set

    fun stop() {
        generation++
        pending?.cancel()
        pending = null
        releasePlayer()
    }

    fun play(id: String) {
        stop()
        if (audioId.isEmpty() || audioDirectory.isEmpty()) return
        val owner = UUID.randomUUID().toString()
        lastOwner = owner
        val token = generation
        pending = scope.launch {
            val credentials = try {
                connection.credentials(audioId,request)
            } catch (e: CancellationException) {
                throw e
            } catch (_: Throwable) {
                // Local verified audio still works when offline.
                withContext(Dispatchers.IO) { runCatching { connection.read(audioId) }.getOrNull() }
                    ?: return@launch
            }
            if (token != generation) return@launch
            val result = try {
                call(
                    JSONObject()
                        .put("target", credentials)
                        .put("directory", audioDirectory)
                        .put("bookId", bookId)
                        .put("wordId", id)
                        .put("owner", owner)
                )
            } catch (e: CancellationException) {
                throw e
            } catch (_: Throwable) {
                return@launch
            }
            if (token != generation) return@launch
            val path = result.optString("path")
            if (path.isEmpty()) return@launch
            if (token != generation) return@launch
            startPlayer(path, token)
        }
    }

    private fun startPlayer(path: String, token: Long) {
        releasePlayer()
        val mp = MediaPlayer()
        player = mp
        try {
            mp.setDataSource(path)
            mp.setOnPreparedListener {
                if (token != generation || player !== mp) {
                    safeRelease(mp)
                } else {
                    try {
                        mp.start()
                    } catch (_: Throwable) {
                        if (player === mp) player = null
                        safeRelease(mp)
                    }
                }
            }
            mp.setOnCompletionListener {
                if (player === mp) player = null
                safeRelease(mp)
            }
            mp.setOnErrorListener { _, _, _ ->
                if (player === mp) player = null
                safeRelease(mp)
                true
            }
            mp.prepareAsync()
        } catch (_: Throwable) {
            if (player === mp) player = null
            safeRelease(mp)
        }
    }

    private fun releasePlayer() {
        val mp = player ?: return
        player = null
        try {
            mp.stop()
        } catch (_: Throwable) {
        }
        safeRelease(mp)
    }

    private fun safeRelease(mp: MediaPlayer) {
        try {
            mp.reset()
        } catch (_: Throwable) {
        }
        try {
            mp.release()
        } catch (_: Throwable) {
        }
    }
}
