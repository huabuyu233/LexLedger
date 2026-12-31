package app.lexledger.android

import android.content.Intent
import android.net.Uri
import android.os.SystemClock
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import org.json.JSONObject

@Composable
internal fun OneDriveLogin(
    call: suspend (String, JSONObject) -> JSONObject,
    onReady: (JSONObject?) -> Unit,
) {
    val latestCall by rememberUpdatedState(call)
    val latestOnReady by rememberUpdatedState(onReady)
    val context = LocalContext.current
    var attempt by remember { mutableIntStateOf(0) }
    var code by remember { mutableStateOf("") }
    var waiting by remember { mutableStateOf(false) }
    var ready by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf("") }

    LaunchedEffect(attempt) {
        if (attempt == 0) return@LaunchedEffect
        try {
            val started = latestCall("onedrive_start", JSONObject())
            ensureActive()
            code = started.getString("userCode")
            val request = JSONObject().put("ticket", started.getString("ticket"))
            var interval = started.getLong("interval") * 1000
            val end = SystemClock.elapsedRealtime() + started.getLong("expiresIn") * 1000
            while (true) {
                delay(interval)
                if (SystemClock.elapsedRealtime() >= end) {
                    message = "登录码已过期，请重新登录。"
                    break
                }
                val polled = latestCall("onedrive_poll", request)
                ensureActive()
                when (polled.getString("status")) {
                    "pending" -> Unit
                    "slow_down" -> interval += 5000
                    "ready" -> {
                        latestOnReady(polled.getJSONObject("target"))
                        ready = true
                        message = ""
                        break
                    }
                    else -> error("login")
                }
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            message = when ((e as? LedgerApiException)?.code) {
                "onedrive_config" -> "此版本未配置有效的 OneDrive 应用 ID 或权限。"
                "onedrive_folder" -> "请先启用个人 OneDrive 并允许访问应用文件夹。"
                else -> "登录未完成，请检查网络或重新登录。"
            }
        } finally {
            code = ""
            waiting = false
        }
    }
    Text("使用个人 Microsoft 账号。可用范围为 OneDrive 中的单词簿应用文件夹。",
        color = LedgerMuted, style = MaterialTheme.typography.bodySmall)
    when {
        ready -> Text("已授权，请保存服务器。")
        code.isNotEmpty() -> {
            Text("长按复制登录码，在微软登录页输入。请勿向他人提供登录码。")
            SelectionContainer { Text(code, style = MaterialTheme.typography.titleLarge) }
            OutlinedButton(onClick = {
                val url = "https://microsoft.com/devicelogin"
                runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) }
                    .onFailure { message = "请手动打开 $url" }
            }) { Text("打开微软登录页") }
            Text("等待授权中…", color = LedgerMuted)
        }
        waiting -> Text("正在获取登录码…")
        else -> OutlinedButton(onClick = {
            message = ""
            waiting = true
            attempt++
        }) { Text("登录 Microsoft 账号") }
    }
    if (message.isNotEmpty()) Text(message, color = MaterialTheme.colorScheme.error)
}
