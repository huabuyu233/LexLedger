package app.lexledger.android

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.net.URI
import java.util.Locale

private val SettingsBlue = Color(0xFF2859BE)
private val SettingsInk = Color(0xFF172944)
private val SettingsMuted = Color(0xFF52647A)
private val SettingsLine = Color(0xFFDCE5F2)
private val SettingsTint = Color(0xFFF3F7FF)
private val SettingsWarning = Color(0xFF87500B)
private val SettingsShape = RoundedCornerShape(16.dp)
private val SettingsUuid = Regex("[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}")
private val SettingsFingerprint = Regex("SHA256:[A-Za-z0-9+/]{43}")

private data class SettingsProfile(val id: String, val name: String)

private fun settingsProfiles(data: JSONObject): List<SettingsProfile> {
    val array = data.optJSONArray("profiles") ?: return emptyList()
    return (0 until array.length()).mapNotNull { index ->
        val item = array.optJSONObject(index) ?: return@mapNotNull null
        val id = item.optString("id")
        if (id.isBlank()) null else SettingsProfile(id, item.optString("name", "用户"))
    }
}

private fun settingsError(error: Exception): String {
    // A bridge exception may contain the request. Never display its raw text.
    val message = error.message.orEmpty()
    return when {
        message.contains("sync_conflict") -> "同步存在冲突，已保留两端数据。请检查后重试。"
        message.contains("study_active") -> "请先结束当前学习会话，再进行同步。"
        message.contains("用户编号无效或已存在") -> "该档案编号无效或已存在。"
        message.contains("not_found") -> "找不到所需档案，请重新读取。"
        else -> "操作失败。请检查设置、网络和服务器权限后重试。"
    }
}

private fun settingsDavUri(input: String): URI? {
    val value = input.trim()
    if (value.isEmpty() || value.any { it.isWhitespace() }) return null
    val address = if (value.contains("://")) value else "https://$value"
    return try {
        val uri = URI(address)
        val scheme = uri.scheme?.lowercase(Locale.ROOT)
        if ((scheme != "https" && scheme != "http") || uri.host.isNullOrBlank() ||
            uri.rawUserInfo != null || uri.rawQuery != null || uri.rawFragment != null ||
            uri.port == 0 || uri.port > 65535
        ) null else uri
    } catch (_: Exception) {
        null
    }
}

private fun settingsReadKey(context: android.content.Context, uri: android.net.Uri): String {
    val stream = context.contentResolver.openInputStream(uri) ?: throw IllegalArgumentException()
    val bytes = stream.use { input ->
        val output = ByteArrayOutputStream()
        val buffer = ByteArray(4096)
        while (true) {
            val count = input.read(buffer)
            if (count < 0) break
            if (output.size() + count > 256 * 1024) throw IllegalArgumentException()
            output.write(buffer, 0, count)
        }
        output.toByteArray()
    }
    return bytes.toString(Charsets.UTF_8).also { require(it.isNotBlank()) }
}

@Composable
private fun SettingsSection(
    title: String,
    subtitle: String,
    expanded: Boolean,
    enabled: Boolean,
    onToggle: () -> Unit,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(
        Modifier.fillMaxWidth().border(1.dp, SettingsLine, SettingsShape),
    ) {
        Row(
            Modifier.fillMaxWidth().clickable(enabled = enabled, onClick = onToggle).padding(16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Text(title, color = SettingsInk, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                Text(subtitle, color = SettingsMuted, style = MaterialTheme.typography.bodySmall)
            }
            AnimatedContent(
                targetState = expanded,
                transitionSpec = { fadeIn(tween(160)) togetherWith fadeOut(tween(110)) },
                label = "settingsSectionToggle",
            ) { open ->
                Text(if (open) "收起" else "展开", color = SettingsBlue, style = MaterialTheme.typography.labelLarge)
            }
        }
        CollapsibleSection(expanded) {
            HorizontalDivider(color = SettingsLine)
            Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp), content = content)
        }
    }
}

@Composable
private fun SettingsField(
    label: String,
    value: String,
    onChange: (String) -> Unit,
    enabled: Boolean,
    hint: String = "",
    secret: Boolean = false,
    multiline: Boolean = false,
    number: Boolean = false,
) {
    OutlinedTextField(
        value = value,
        onValueChange = onChange,
        modifier = Modifier.fillMaxWidth(),
        enabled = enabled,
        label = { Text(label) },
        placeholder = if (hint.isEmpty()) null else { { Text(hint) } },
        singleLine = !multiline,
        minLines = if (multiline) 3 else 1,
        visualTransformation = if (secret) PasswordVisualTransformation() else androidx.compose.ui.text.input.VisualTransformation.None,
        keyboardOptions = KeyboardOptions(keyboardType = when {
            secret -> KeyboardType.Password
            number -> KeyboardType.Number
            else -> KeyboardType.Text
        }),
        shape = RoundedCornerShape(12.dp),
    )
}

@Composable
private fun SettingsChoice(label: String, selected: Boolean, enabled: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier) {
    if (selected) {
        Button(onClick = onClick, enabled = enabled, modifier = modifier, shape = RoundedCornerShape(12.dp)) { Text(label) }
    } else {
        OutlinedButton(onClick = onClick, enabled = enabled, modifier = modifier, shape = RoundedCornerShape(12.dp)) { Text(label) }
    }
}

@Composable
fun SettingsDialog(call: suspend (String, JSONObject) -> JSONObject, onReload: () -> Unit, close: () -> Unit) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val clipboard = LocalClipboardManager.current
    var busy by remember { mutableStateOf(true) }
    var loaded by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    var notice by remember { mutableStateOf("") }
    var accent by remember { mutableStateOf("us") }
    var hour by remember { mutableIntStateOf(4) }
    var profiles by remember { mutableStateOf(emptyList<SettingsProfile>()) }
    var active by remember { mutableStateOf("") }
    var selected by remember { mutableStateOf("") }
    var confirmSwitch by remember { mutableStateOf(false) }
    var showPreferences by remember { mutableStateOf(true) }
    var showProfiles by remember { mutableStateOf(false) }
    var showCreate by remember { mutableStateOf(false) }
    var showSync by remember { mutableStateOf(false) }
    var profileName by remember { mutableStateOf("") }
    var pairId by remember { mutableStateOf("") }
    var useSftp by remember { mutableStateOf(false) }
    var useKey by remember { mutableStateOf(false) }
    var davUrl by remember { mutableStateOf("") }
    var davUser by remember { mutableStateOf("") }
    var allowHttp by remember { mutableStateOf(false) }
    var host by remember { mutableStateOf("") }
    var port by remember { mutableStateOf("22") }
    var directory by remember { mutableStateOf("") }
    var sshUser by remember { mutableStateOf("") }
    var fingerprint by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var privateKey by remember { mutableStateOf("") }
    var passphrase by remember { mutableStateOf("") }

    fun clearSecrets() {
        password = ""
        privateKey = ""
        passphrase = ""
    }

    fun operation(work: suspend () -> Unit) {
        if (busy) return
        busy = true
        error = ""
        notice = ""
        scope.launch {
            try {
                work()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (failure: Exception) {
                error = settingsError(failure)
            } finally {
                busy = false
            }
        }
    }

    suspend fun load() {
        val prefs = call("get_settings", JSONObject())
        val list = call("list_profiles", JSONObject())
        accent = if (prefs.optString("accent") == "uk") "uk" else "us"
        hour = prefs.optInt("hour", 4).coerceIn(0, 23)
        profiles = settingsProfiles(list)
        active = list.optString("active")
        selected = active
        loaded = active.isNotBlank() && profiles.isNotEmpty()
        if (!loaded) error = "无法读取用户档案，请重试。"
    }

    LaunchedEffect(Unit) {
        try {
            load()
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (failure: Exception) {
            error = settingsError(failure)
        } finally {
            busy = false
        }
    }

    val keyPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            operation {
                privateKey = ""
                try {
                    privateKey = withContext(Dispatchers.IO) { settingsReadKey(context, uri) }
                    notice = "私钥已载入，仅保留在本次设置中。"
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (_: Exception) {
                    error = "无法读取私钥，或文件为空、超过 256 KB。"
                }
            }
        }
    }

    fun finish() {
        clearSecrets()
        onReload()
    }

    fun dismiss() {
        if (!busy) {
            clearSecrets()
            close()
        }
    }

    fun createProfile() {
        val name = profileName.trim()
        val id = pairId.trim().lowercase(Locale.ROOT)
        if (name.isEmpty() || name.length > 64) {
            error = "请输入 1 至 64 字的档案名称。"
            return
        }
        if (id.isNotEmpty() && !SettingsUuid.matches(id)) {
            error = "请输入源设备的完整档案编号。"
            return
        }
        operation {
            val params = JSONObject().put("name", name)
            if (id.isNotEmpty()) params.put("profileId", id)
            val created = call("create_profile", params)
            val profile = SettingsProfile(created.getString("id"), created.getString("name"))
            profiles = profiles + profile
            selected = profile.id
            confirmSwitch = false
            profileName = ""
            pairId = ""
            showCreate = false
            notice = "档案已创建，选择切换后即可使用。"
        }
    }

    fun sync() {
        val target = JSONObject()
        if (!useSftp) {
            val uri = settingsDavUri(davUrl)
            if (uri == null) {
                error = "请输入有效的 HTTPS 或 HTTP 目录地址，地址中不能包含账号、密码、查询或片段。"
                return
            }
            if (uri.scheme.equals("http", ignoreCase = true) && !allowHttp) {
                error = "HTTP 会明文传输账号、密码和数据，请勾选确认。"
                return
            }
            if (davUser.trim().isEmpty() || davUser.contains(':') || password.isEmpty()) {
                error = "请输入有效的 WebDAV 账号和密码。"
                return
            }
            target.put("type", "webdav").put("url", uri.toASCIIString())
                .put("username", davUser.trim()).put("password", password)
                .put("allowHttp", uri.scheme.equals("http", ignoreCase = true) && allowHttp)
        } else {
            val server = host.trim()
            val serverPort = port.toIntOrNull()
            if (server.isEmpty() || server.any { it.isWhitespace() || it in "/@?#" } ||
                server.contains("://") || serverPort == null || serverPort !in 1..65535 ||
                directory.isBlank() || sshUser.isBlank() || !SettingsFingerprint.matches(fingerprint.trim())
            ) {
                error = "请检查主机、端口、目录、账号和 SHA256 指纹。"
                return
            }
            if ((!useKey && password.isEmpty()) || (useKey && privateKey.isBlank())) {
                error = if (useKey) "请粘贴私钥正文或选择私钥文件。" else "请输入 SFTP 密码。"
                return
            }
            target.put("type", "sftp").put("host", server).put("port", serverPort)
                .put("directory", directory.trim()).put("username", sshUser.trim())
                .put("hostKeySha256", fingerprint.trim())
            if (useKey) {
                target.put("privateKey", privateKey)
                if (passphrase.isNotEmpty()) target.put("passphrase", passphrase)
            } else target.put("password", password)
        }
        operation {
            try {
                call("sync_now", JSONObject().put("profileId", active).put("target", target))
            } finally {
                clearSecrets()
            }
            finish()
        }
    }

    val colors = lightColorScheme(
        primary = SettingsBlue, onPrimary = Color.White, background = Color.White,
        surface = Color.White, onSurface = SettingsInk, onBackground = SettingsInk,
        outline = SettingsLine, secondary = SettingsBlue,
    )

    Dialog(
        onDismissRequest = { dismiss() },
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        MaterialTheme(colorScheme = colors) {
            AnimatedDialogSurface(
                modifier = Modifier.padding(horizontal = 16.dp, vertical = 20.dp)
                    .widthIn(max = 520.dp).fillMaxWidth().heightIn(max = 760.dp),
                shape = RoundedCornerShape(24.dp), color = Color.White, tonalElevation = 0.dp,
                shadowElevation = 8.dp,
            ) {
                Column {
                    Row(
                        Modifier.fillMaxWidth().padding(start = 20.dp, end = 12.dp, top = 14.dp, bottom = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text("设置", color = SettingsInk, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold)
                            Text("学习偏好与数据同步", color = SettingsMuted, style = MaterialTheme.typography.bodySmall)
                        }
                        TextButton(onClick = { dismiss() }, enabled = !busy) { Text("关闭") }
                    }
                    HorizontalDivider(color = SettingsLine)
                    Column(
                        Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        if (busy) {
                            LinearProgressIndicator(Modifier.fillMaxWidth())
                            Text("正在处理，请稍候…", color = SettingsMuted, style = MaterialTheme.typography.bodySmall)
                        }
                        if (error.isNotEmpty()) Text(error, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
                        if (notice.isNotEmpty()) Text(notice, color = SettingsBlue, style = MaterialTheme.typography.bodyMedium)
                        if (!loaded && !busy) {
                            Button(onClick = { operation { load() } }) { Text("重新读取设置") }
                        }
                        if (loaded) {
                            SettingsSection("学习偏好", "音标与学习日换日时间", showPreferences, !busy, { showPreferences = !showPreferences }) {
                                Text("音标偏好", color = SettingsInk, fontWeight = FontWeight.SemiBold)
                                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    SettingsChoice("美式", accent == "us", !busy, { accent = "us" }, Modifier.weight(1f))
                                    SettingsChoice("英式", accent == "uk", !busy, { accent = "uk" }, Modifier.weight(1f))
                                }
                                Text("换日时间", color = SettingsInk, fontWeight = FontWeight.SemiBold)
                                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
                                    OutlinedButton(onClick = { hour = (hour + 23) % 24 }, enabled = !busy, modifier = Modifier.semantics { contentDescription = "上一小时" }) { Text("−") }
                                    Text(String.format(Locale.ROOT, "%02d:00", hour), color = SettingsInk, style = MaterialTheme.typography.titleLarge)
                                    OutlinedButton(onClick = { hour = (hour + 1) % 24 }, enabled = !busy, modifier = Modifier.semantics { contentDescription = "下一小时" }) { Text("+") }
                                }
                                Text("此时间后开始统计新一天的学习。", color = SettingsMuted, style = MaterialTheme.typography.bodySmall)
                                Button(onClick = {
                                    operation {
                                        call("update_settings", JSONObject().put("changes", JSONObject().put("accent", accent).put("hour", hour)))
                                        finish()
                                    }
                                }, enabled = !busy) { Text("保存学习偏好") }
                            }
                            SettingsSection("用户档案", "切换、创建或配对设备", showProfiles, !busy, { showProfiles = !showProfiles }) {
                                Text("当前档案", color = SettingsMuted, style = MaterialTheme.typography.labelMedium)
                                Text(profiles.find { it.id == active }?.name ?: "用户", color = SettingsInk, fontWeight = FontWeight.SemiBold)
                                Text(active, color = SettingsMuted, style = MaterialTheme.typography.bodySmall)
                                TextButton(onClick = { clipboard.setText(AnnotatedString(active)) }, enabled = !busy) { Text("复制档案编号") }
                                HorizontalDivider(color = SettingsLine)
                                Text("选择档案", color = SettingsInk, fontWeight = FontWeight.SemiBold)
                                profiles.forEach { profile ->
                                    Row(
                                        Modifier.fillMaxWidth().clickable(enabled = !busy) { selected = profile.id; confirmSwitch = false },
                                        verticalAlignment = Alignment.CenterVertically,
                                    ) {
                                        RadioButton(selected = selected == profile.id, onClick = null, enabled = !busy)
                                        Spacer(Modifier.width(8.dp))
                                        Text(profile.name + if (profile.id == active) "（当前）" else "", color = SettingsInk)
                                    }
                                }
                                if (confirmSwitch) {
                                    Text("切换后将重新加载，原档案数据会保留。", color = SettingsMuted, style = MaterialTheme.typography.bodySmall)
                                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                        Button(onClick = { operation { call("select_profile", JSONObject().put("profileId", selected)); finish() } }, enabled = !busy) { Text("确认切换") }
                                        TextButton(onClick = { confirmSwitch = false }, enabled = !busy) { Text("取消") }
                                    }
                                } else {
                                    Button(onClick = { confirmSwitch = true }, enabled = !busy && selected != active) { Text("切换档案") }
                                }
                                TextButton(onClick = { showCreate = !showCreate }, enabled = !busy) { Text(if (showCreate) "收起创建" else "创建档案或配对") }
                                if (showCreate) {
                                    SettingsField("档案名称", profileName, { if (it.length <= 64) profileName = it }, !busy)
                                    SettingsField("源设备档案编号（可选）", pairId, { pairId = it }, !busy, "UUID")
                                    Text("配对时填写源设备的编号，创建并切换后连接同一服务器目录。", color = SettingsMuted, style = MaterialTheme.typography.bodySmall)
                                    Button(onClick = { createProfile() }, enabled = !busy && profileName.isNotBlank()) { Text("创建档案") }
                                }
                            }
                            SettingsSection("手动同步", "通过 WebDAV 或 SFTP 连接", showSync, !busy, {
                                showSync = !showSync
                                if (!showSync) clearSecrets()
                            }) {
                                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    SettingsChoice("WebDAV", !useSftp, !busy, { useSftp = false; allowHttp = false; clearSecrets() }, Modifier.weight(1f))
                                    SettingsChoice("SFTP", useSftp, !busy, { useSftp = true; allowHttp = false; clearSecrets() }, Modifier.weight(1f))
                                }
                                if (!useSftp) {
                                    SettingsField("WebDAV 专用目录", davUrl, { davUrl = it; allowHttp = false }, !busy, "https://dav.example.org/lexledger/")
                                    Text("省略协议时默认使用 HTTPS。请勿在地址中填写密钥。", color = SettingsMuted, style = MaterialTheme.typography.bodySmall)
                                    if (davUrl.trim().startsWith("http://", ignoreCase = true)) {
                                        Row(
                                            Modifier.fillMaxWidth().background(Color(0xFFFFF5E5), RoundedCornerShape(12.dp))
                                                .clickable(enabled = !busy) { allowHttp = !allowHttp }.padding(8.dp),
                                            verticalAlignment = Alignment.CenterVertically,
                                        ) {
                                            Checkbox(checked = allowHttp, onCheckedChange = { allowHttp = it }, enabled = !busy)
                                            Text("我了解 HTTP 会明文传输账号、密码和学习数据，仍要使用。", color = SettingsWarning, style = MaterialTheme.typography.bodySmall)
                                        }
                                    }
                                    SettingsField("账号", davUser, { davUser = it }, !busy)
                                    SettingsField("密码或应用密码", password, { password = it }, !busy, secret = true)
                                } else {
                                    SettingsField("主机", host, { host = it }, !busy, "sftp.example.org")
                                    SettingsField("端口", port, { port = it }, !busy, number = true)
                                    SettingsField("专用目录", directory, { directory = it }, !busy, "/data/lexledger")
                                    SettingsField("账号", sshUser, { sshUser = it }, !busy)
                                    SettingsField("服务器 SHA256 指纹", fingerprint, { fingerprint = it }, !busy, "SHA256:…")
                                    Text("请通过可信渠道核对服务器主机密钥指纹。", color = SettingsMuted, style = MaterialTheme.typography.bodySmall)
                                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                        SettingsChoice("密码", !useKey, !busy, { useKey = false; clearSecrets() }, Modifier.weight(1f))
                                        SettingsChoice("SSH 私钥", useKey, !busy, { useKey = true; clearSecrets() }, Modifier.weight(1f))
                                    }
                                    if (useKey) {
                                        SettingsField("私钥正文", privateKey, { privateKey = it }, !busy, secret = true, multiline = true)
                                        OutlinedButton(onClick = { keyPicker.launch(arrayOf("*/*")) }, enabled = !busy) { Text("选择私钥文件") }
                                        SettingsField("私钥口令（如有）", passphrase, { passphrase = it }, !busy, secret = true)
                                    } else {
                                        SettingsField("SFTP 密码", password, { password = it }, !busy, secret = true)
                                    }
                                }
                                Text("凭据仅用于本次连接。服务器可读取同步数据，请使用单独授权的目录。", color = SettingsMuted, style = MaterialTheme.typography.bodySmall)
                                Button(onClick = { sync() }, enabled = !busy && active.isNotEmpty()) { Text("立即同步") }
                            }
                        }
                    }
                }
            }
        }
    }
}
