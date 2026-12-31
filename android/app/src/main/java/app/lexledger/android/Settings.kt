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
        Modifier.fillMaxWidth().border(1.dp, LedgerLine, SettingsShape),
    ) {
        Row(
            Modifier.fillMaxWidth().clickable(enabled = enabled, onClick = onToggle).padding(16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Text(title, color = LedgerInk, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                Text(subtitle, color = LedgerMuted, style = MaterialTheme.typography.bodySmall)
            }
            AnimatedContent(
                targetState = expanded,
                transitionSpec = { fadeIn(tween(160)) togetherWith fadeOut(tween(110)) },
                label = "settingsSectionToggle",
            ) { open ->
                Text(if (open) "收起" else "展开", color = LedgerBlue, style = MaterialTheme.typography.labelLarge)
            }
        }
        CollapsibleSection(expanded) {
            HorizontalDivider(color = LedgerLine)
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
        Button(onClick = onClick, enabled = enabled, modifier = modifier, shape = RoundedCornerShape(12.dp),
            contentPadding = PaddingValues(horizontal = 6.dp, vertical = 10.dp)) { Text(label) }
    } else {
        OutlinedButton(onClick = onClick, enabled = enabled, modifier = modifier, shape = RoundedCornerShape(12.dp),
            contentPadding = PaddingValues(horizontal = 6.dp, vertical = 10.dp)) { Text(label) }
    }
}

@Composable
fun SettingsDialog(
    call: suspend (String, JSONObject) -> JSONObject,
    connection: DeviceConnection,
    syncNeedsApproval: Boolean,
    onSync: (JSONObject?, Boolean, String) -> Unit,
    onReload: () -> Unit,
    close: () -> Unit,
) {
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
    var current by remember { mutableStateOf(connection.active) }
    var directories by remember { mutableStateOf(connection.entries) }
    var editing by remember { mutableStateOf<String?>(null) }
    var removeId by remember { mutableStateOf<String?>(null) }
    var panel by remember { mutableStateOf("") }
    var syncName by remember { mutableStateOf("") }
    var profileName by remember { mutableStateOf("") }
    var pairId by remember { mutableStateOf("") }
    var provider by remember { mutableStateOf("WebDAV") }
    var driveTarget by remember { mutableStateOf<JSONObject?>(null) }
    var useKey by remember { mutableStateOf(false) }
    var davUrl by remember { mutableStateOf("") }
    var davUser by remember { mutableStateOf("") }
    var allowHttp by remember { mutableStateOf(false) }
    var host by remember { mutableStateOf("") }
    var port by remember { mutableStateOf("22") }
    var sshUser by remember { mutableStateOf("") }
    var fingerprint by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var privateKey by remember { mutableStateOf("") }
    var passphrase by remember { mutableStateOf("") }

    fun clearSecrets() {
        driveTarget = null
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
                    notice = "私钥已载入。勾选启动同步后会在本机加密保存。"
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
        var target = JSONObject()
        if (provider == "OneDrive") {
            target = driveTarget ?: return
        } else if (provider == "坚果云") {
            if (davUser.isBlank() || davUser.contains(':') || password.isBlank()) {
                error = "请填写坚果云账号和应用密码。"
                return
            }
            target.put("type","jianguoyun").put("username",davUser.trim()).put("password",password.trim())
        } else if (provider == "WebDAV") {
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
                sshUser.isBlank() || !SettingsFingerprint.matches(fingerprint.trim())
            ) {
                error = "请检查主机、端口、目录、账号和 SHA256 指纹。"
                return
            }
            if ((!useKey && password.isEmpty()) || (useKey && privateKey.isBlank())) {
                error = if (useKey) "请粘贴私钥正文或选择私钥文件。" else "请输入 SFTP 密码。"
                return
            }
            target.put("type", "sftp").put("host", server).put("port", serverPort)
                .put("directory", "/").put("username", sshUser.trim())
                .put("hostKeySha256", fingerprint.trim())
            if (useKey) {
                target.put("privateKey", privateKey)
                if (passphrase.isNotEmpty()) target.put("passphrase", passphrase)
            } else target.put("password", password)
        }
        if(syncName.isBlank()||directories.any{it.key!=editing&&it.value.substringAfter(" · ").equals(syncName.trim(),true)}){
            error="请填写不重复的服务器名称。";return
        }
        operation{
            withContext(Dispatchers.IO){connection.save(target,syncName,editing?.takeIf{it.isNotBlank()})}
            clearSecrets();editing=null;directories=connection.entries;panel=""
            notice="已保存服务器。请在实时同步、定时备份或单词发音中分别选择。"
        }
    }

    Dialog(
        onDismissRequest = { dismiss() },
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        CompositionLocalProvider(LocalContentColor provides LedgerInk) {
            AnimatedDialogSurface(
                modifier = Modifier.padding(horizontal = 16.dp, vertical = 20.dp)
                    .widthIn(max = 520.dp).fillMaxWidth().heightIn(max = 760.dp),
                shape = RoundedCornerShape(24.dp), color = LedgerPaper, tonalElevation = 0.dp,
                shadowElevation = 8.dp,
            ) {
                Column {
                    Row(
                        Modifier.fillMaxWidth().padding(start = 20.dp, end = 12.dp, top = 14.dp, bottom = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text("设置", color = LedgerInk, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold)
                            Text("学习偏好与数据同步", color = LedgerMuted, style = MaterialTheme.typography.bodySmall)
                        }
                        TextButton(onClick = { dismiss() }, enabled = !busy) { Text("关闭") }
                    }
                    HorizontalDivider(color = LedgerLine)
                    Column(
                        Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        if (busy) {
                            LinearProgressIndicator(Modifier.fillMaxWidth())
                            Text("正在处理，请稍候…", color = LedgerMuted, style = MaterialTheme.typography.bodySmall)
                        }
                        if (error.isNotEmpty()) Text(error, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
                        if (notice.isNotEmpty()) Text(notice, color = LedgerBlue, style = MaterialTheme.typography.bodyMedium)
                        if (!loaded && !busy) {
                            Button(onClick = { operation { load() } }) { Text("重新读取设置") }
                        }
                        if (loaded) {
                            SettingsSection("学习偏好", "外观、音标与换日时间", showPreferences, !busy, { showPreferences = !showPreferences }) {
                                val appearance = LocalAppearance.current
                                Text("外观", color = LedgerInk, fontWeight = FontWeight.SemiBold)
                                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                    Appearance.entries.forEach { mode ->
                                        SettingsChoice(mode.title, mode == appearance.mode, !busy,
                                            { appearance.select(mode) }, Modifier.weight(1f))
                                    }
                                }
                                Text("音标偏好", color = LedgerInk, fontWeight = FontWeight.SemiBold)
                                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    SettingsChoice("美式", accent == "us", !busy, { accent = "us" }, Modifier.weight(1f))
                                    SettingsChoice("英式", accent == "uk", !busy, { accent = "uk" }, Modifier.weight(1f))
                                }
                                Text("换日时间", color = LedgerInk, fontWeight = FontWeight.SemiBold)
                                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
                                    OutlinedButton(onClick = { hour = (hour + 23) % 24 }, enabled = !busy, modifier = Modifier.semantics { contentDescription = "上一小时" }) { Text("−") }
                                    Text(String.format(Locale.ROOT, "%02d:00", hour), color = LedgerInk, style = MaterialTheme.typography.titleLarge)
                                    OutlinedButton(onClick = { hour = (hour + 1) % 24 }, enabled = !busy, modifier = Modifier.semantics { contentDescription = "下一小时" }) { Text("+") }
                                }
                                Text("此时间后开始统计新一天的学习。", color = LedgerMuted, style = MaterialTheme.typography.bodySmall)
                                Button(onClick = {
                                    operation {
                                        call("update_settings", JSONObject().put("changes", JSONObject().put("accent", accent).put("hour", hour)))
                                        finish()
                                    }
                                }, enabled = !busy) { Text("保存学习偏好") }
                            }
                            SettingsSection("用户档案", "切换、创建或配对设备", showProfiles, !busy, { showProfiles = !showProfiles }) {
                                Text("当前档案", color = LedgerMuted, style = MaterialTheme.typography.labelMedium)
                                Text(profiles.find { it.id == active }?.name ?: "用户", color = LedgerInk, fontWeight = FontWeight.SemiBold)
                                Text(active, color = LedgerMuted, style = MaterialTheme.typography.bodySmall)
                                TextButton(onClick = { clipboard.setText(AnnotatedString(active)) }, enabled = !busy) { Text("复制档案编号") }
                                HorizontalDivider(color = LedgerLine)
                                Text("选择档案", color = LedgerInk, fontWeight = FontWeight.SemiBold)
                                profiles.forEach { profile ->
                                    Row(
                                        Modifier.fillMaxWidth().clickable(enabled = !busy) { selected = profile.id; confirmSwitch = false },
                                        verticalAlignment = Alignment.CenterVertically,
                                    ) {
                                        RadioButton(selected = selected == profile.id, onClick = null, enabled = !busy)
                                        Spacer(Modifier.width(8.dp))
                                        Text(profile.name + if (profile.id == active) "（当前）" else "", color = LedgerInk)
                                    }
                                }
                                if (confirmSwitch) {
                                    Text("切换后将重新加载，原档案数据会保留。", color = LedgerMuted, style = MaterialTheme.typography.bodySmall)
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
                                    Text("配对时填写源设备的编号，创建并切换后连接同一服务器目录。", color = LedgerMuted, style = MaterialTheme.typography.bodySmall)
                                    Button(onClick = { createProfile() }, enabled = !busy && profileName.isNotBlank()) { Text("创建档案") }
                                }
                            }
                            SettingsSection("文件服务器", "已添加 ${directories.size} 台", showSync, !busy, {
                                showSync=!showSync
                                if(!showSync){clearSecrets();editing=null}
                            }){
                                if(editing==null){
                                    directories.forEach{(id,label)->
                                        val used=id==current||id in connection.backups||id==connection.audioId
                                        Text(label)
                                        if(used) Text("使用中，取消同步、备份或发音后可修改",color=LedgerMuted)
                                        else Row{
                                            TextButton(enabled=!busy,onClick={
                                                editing=id;syncName=label.substringAfter(" · ")
                                                provider=label.substringBefore(" · ").takeIf { it in listOf("坚果云","OneDrive","SFTP") } ?: "WebDAV"
                                                davUrl="";davUser="";allowHttp=false
                                                clearSecrets()
                                            }){Text("重新配置")}
                                            TextButton(enabled=!busy,onClick={removeId=id}){Text("移除")}
                                        }
                                    }
                                    Button(enabled=!busy,onClick={
                                        editing="";syncName="";davUrl="";host="";davUser="";sshUser="";provider="WebDAV";allowHttp=false;clearSecrets()
                                    }){ Text("添加文件服务器") }
                                }else{
                                SettingsField("服务器名称（必填）",syncName,{syncName=it.take(32)},!busy,"例如 家里的 NAS")
                                listOf(listOf("坚果云","OneDrive"),listOf("WebDAV","SFTP")).forEach { row ->
                                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                        row.forEach { kind ->
                                            SettingsChoice(kind, provider == kind, !busy, {
                                                if (provider != kind) {
                                                    provider = kind
                                                    davUser = ""
                                                    allowHttp = false
                                                    clearSecrets()
                                                }
                                            }, Modifier.weight(1f))
                                        }
                                    }
                                }
                                if (provider == "OneDrive") {
                                    OneDriveLogin(call) { driveTarget = it }
                                } else if (provider == "坚果云") {
                                    SettingsField("坚果云账号",davUser,{davUser=it},!busy,"注册邮箱")
                                    SettingsField("坚果云应用密码",password,{password=it},!busy,secret=true)
                                    Text("登录坚果云官网，在「账户信息 → 安全选项 → 第三方应用管理」为单词簿生成应用密码。请勿填写登录密码。",
                                        color = LedgerMuted, style = MaterialTheme.typography.bodySmall)
                                } else if (provider == "WebDAV") {
                                    SettingsField("WebDAV 服务根地址", davUrl, { davUrl = it; allowHttp = false }, !busy, "https://dav.example.org/lexledger/")
                                    Text("省略协议时默认使用 HTTPS。请勿在地址中填写密钥。", color = LedgerMuted, style = MaterialTheme.typography.bodySmall)
                                    if (davUrl.trim().startsWith("http://", ignoreCase = true)) {
                                        Row(
                                            Modifier.fillMaxWidth().background(LedgerGoldSoft, RoundedCornerShape(12.dp))
                                                .clickable(enabled = !busy) { allowHttp = !allowHttp }.padding(8.dp),
                                            verticalAlignment = Alignment.CenterVertically,
                                        ) {
                                            Checkbox(checked = allowHttp, onCheckedChange = { allowHttp = it }, enabled = !busy)
                                            Text("我了解 HTTP 会明文传输账号、密码和学习数据，仍要使用。", color = LedgerGold, style = MaterialTheme.typography.bodySmall)
                                        }
                                    }
                                    SettingsField("账号", davUser, { davUser = it }, !busy)
                                    SettingsField("密码或应用密码", password, { password = it }, !busy, secret = true)
                                } else {
                                    SettingsField("主机", host, { host = it }, !busy, "sftp.example.org")
                                    SettingsField("端口", port, { port = it }, !busy, number = true)
                                    SettingsField("账号", sshUser, { sshUser = it }, !busy)
                                    SettingsField("服务器 SHA256 指纹", fingerprint, { fingerprint = it }, !busy, "SHA256:…")
                                    Text("请通过可信渠道核对服务器主机密钥指纹。", color = LedgerMuted, style = MaterialTheme.typography.bodySmall)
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
                                Text("凭据只在本机加密保存，所有词书共用。服务器可读取同步与备份内容。",color=LedgerMuted)
                                Row{
                                    TextButton(onClick={editing=null;clearSecrets()},enabled=!busy){Text("取消")}
                                    Button(onClick={sync()},enabled=!busy && (provider != "OneDrive" || driveTarget != null)){Text("保存服务器")}
                                }
                                }
                            }
                            val audioAvailable = directories.isNotEmpty()
                            val audioSubtitle = when {
                                connection.audioId.isEmpty() -> if (audioAvailable) "未开启" else "请先添加文件服务器"
                                connection.audioDirectory.isEmpty() -> "未配置目录"
                                else -> directories[connection.audioId] ?: "未开启"
                            }
                            SettingsSection("单词发音", audioSubtitle, panel == "单词发音", audioAvailable && !busy, {
                                panel = if (panel == "单词发音") "" else "单词发音"
                            }) {
                                var audioId by remember { mutableStateOf(connection.audioId) }
                                var audioPath by remember { mutableStateOf(connection.audioDirectory) }
                                var audioPicker by remember { mutableStateOf("") }
                                Text("独立于同步和备份。选择服务器和目录后才能开启；未配置时不播放发音。", color = LedgerMuted, style = MaterialTheme.typography.bodySmall)
                                Row(Modifier.fillMaxWidth().clickable(enabled = !busy) { audioId = "" }, verticalAlignment = Alignment.CenterVertically) {
                                    RadioButton(audioId.isEmpty(), { audioId = "" }, enabled = !busy)
                                    Text("关闭单词发音")
                                }
                                directories.forEach { (k, label) ->
                                    val selected = audioId == k
                                    Row(Modifier.fillMaxWidth().clickable(enabled = !busy) {
                                        if (audioId != k) {
                                            audioId = k
                                            audioPath = ""
                                        }
                                    }, verticalAlignment = Alignment.CenterVertically) {
                                        RadioButton(selected, {
                                            if (audioId != k) {
                                                audioId = k
                                                audioPath = ""
                                            }
                                        }, enabled = !busy)
                                        Text(label)
                                    }
                                    if (selected) {
                                        Row(verticalAlignment = Alignment.CenterVertically) {
                                            OutlinedTextField(audioPath, { audioPath = it }, Modifier.weight(1f),
                                                label = { Text("发音资源目录") },
                                                placeholder = { Text("例如 单词发音") }, singleLine = true)
                                            TextButton(onClick = { audioPicker = k }, enabled = !busy) { Text("浏览") }
                                        }
                                    }
                                }
                                if (audioPicker.isNotEmpty()) RemotePicker(call, connection, audioPicker, audioPath) { result ->
                                    if (result != null) audioPath = result
                                    audioPicker = ""
                                }
                                Text("请选择「单词发音」目录，其中可放置 wiktionary-ipa-audio-en 和 us-b-v1。原有词库路径仍可使用。", color = LedgerMuted, style = MaterialTheme.typography.bodySmall)
                                Text("可直接粘贴目录路径。", color = LedgerMuted, style = MaterialTheme.typography.bodySmall)
                                Button(enabled = !busy, onClick = {
                                    operation {
                                        if (audioId.isNotEmpty()) {
                                            val value = audioPath.trim()
                                            if (value.isEmpty()) {
                                                error = "请选择包含 metadata.jsonl 和 audio 的根目录，或关闭单词发音。"
                                                return@operation
                                            }
                                            if (value.contains("://") || value.contains('\\') || value.split('/').any { it == "." || it == ".." } ||
                                                (directories[audioId]?.startsWith("SFTP") == true && !value.startsWith("/"))) {
                                                error = "请检查目录，SFTP 需要绝对路径。"
                                                return@operation
                                            }
                                            connection.saveAudio(audioId, value)
                                        } else connection.saveAudio("", "")
                                        panel = ""
                                        notice = "已保存单词发音设置"
                                    }
                                }) { Text("保存设置") }
                            }
                            for(backup in listOf(false,true))key(backup){
                                val title=if(backup)"定时备份" else "实时同步"
                                val available=directories.isNotEmpty()
                                val subtitle=when{
                                    !available->"请先添加文件服务器"
                                    backup->"已选择 ${connection.backups.size} 台"
                                    current.isNotEmpty() && syncNeedsApproval -> "首次上传待确认，请点「立即检查」"
                                    else->directories[current]?:"未开启"
                                }
                                SettingsSection(title,subtitle,panel==title,available&&!busy,{
                                    panel=if(panel==title)"" else title
                                }){
                                    var id by remember {mutableStateOf(current)}
                                    var paths by remember {mutableStateOf(directories.keys.associateWith{connection.path(it,backup)})}
                                    var hours by remember {mutableIntStateOf(connection.hours)}
                                    var keep by remember {mutableIntStateOf(connection.keep)}
                                    var picker by remember {mutableStateOf("")}
                                    if(!backup){
                                        Text("请尽量一次只在一台设备上学习，换设备前先同步。",color=LedgerMuted)
                                        Row(Modifier.fillMaxWidth().clickable{id=""},verticalAlignment=Alignment.CenterVertically){
                                            RadioButton(id.isEmpty(),{id=""});Text("关闭实时同步")
                                        }
                                    }else Text("可多选。应用运行时定时备份，错过的任务在下次打开时补做。",color=LedgerMuted)
                                    directories.forEach{(k,label)->
                                        val selected=if(backup)paths[k]!=null else id==k
                                        val toggle:()->Unit={if(backup)paths=paths+(k to if(selected)null else "") else id=k}
                                        Row(Modifier.fillMaxWidth().clickable(onClick=toggle),verticalAlignment=Alignment.CenterVertically){
                                            if(backup)Checkbox(selected,{toggle()}) else RadioButton(selected,toggle)
                                            Text(label)
                                        }
                                        if(selected){
                                            val hint=when{paths[k]==null->"沿用旧连接目录";backup->"默认 · 单词簿/备份/";else->"默认 · 单词簿/同步/"}
                                            Row(verticalAlignment=Alignment.CenterVertically){
                                                OutlinedTextField(paths[k].orEmpty(),{paths=paths+(k to it)},Modifier.weight(1f),
                                                    label={Text(if(backup)"备份目录" else "同步目录")},placeholder={Text(hint)},singleLine=true)
                                                TextButton(onClick={picker=k}){Text("浏览")}
                                            }
                                            if(!paths[k].isNullOrEmpty())TextButton(onClick={paths=paths+(k to "")}){Text("恢复默认")}
                                            if(backup)connection.status(k)?.let{Text(it,color=LedgerMuted)}
                                        }
                                    }
                                    if(picker.isNotEmpty())RemotePicker(call,connection,picker,paths[picker].orEmpty()){result->
                                        if(result!=null)paths=paths+(picker to result)
                                        picker=""
                                    }
                                    if(backup&&paths.values.any{it!=null}){
                                        ScheduleChoice("备份间隔（小时）",hours,listOf(1,6,24,168)){hours=it}
                                        ScheduleChoice("保留份数",keep,listOf(7,15,30,60,90)){keep=it}
                                    }
                                    Text("可直接粘贴路径，留空使用默认目录。",color=LedgerMuted)
                                    Button(enabled=!busy,onClick={
                                        operation{
                                            fun clean(v:String)=v.split('/').filter{it.isNotEmpty()}.joinToString("/")
                                            for((k,v) in paths){
                                                if(v==null||(!backup&&k!=id))continue
                                                val path=v.trim()
                                                if(path.contains("://")||path.contains('\\')||path.split('/').any{it=="."||it==".."}||
                                                    (path.isNotEmpty()&&directories[k]?.startsWith("SFTP")==true&&!path.startsWith("/"))){
                                                    error="请检查路径，SFTP 需要绝对路径。";return@operation
                                                }
                                                val other=connection.path(k,!backup)
                                                if(other!=null&&(!backup||k==current)&&clean(path.ifEmpty{if(backup)"单词簿/备份" else "单词簿/同步"})==
                                                    clean(other.ifEmpty{if(backup)"单词簿/同步" else "单词簿/备份"})){
                                                    error="同步和备份请使用不同目录。";return@operation
                                                }
                                            }
                                            if(backup){
                                                connection.schedule(paths.mapNotNull{(k,v)->v?.let{k to it.trim()}}.toMap(),hours,keep)
                                                connection.backup(call)
                                            }else{
                                                connection.configure(id,paths[id]?.trim());current=id
                                                if(id.isNotEmpty())onSync(null,false,"")
                                            }
                                            panel="";notice="已保存$title"
                                        }
                                    }){Text("保存设置")}
                                    if(!backup&&current.isNotEmpty())TextButton(onClick={onSync(null,false,"")},enabled=!busy){Text("立即检查")}
                                    if(backup&&connection.backups.isNotEmpty())TextButton(onClick={operation{connection.backup(call,true);notice="已完成备份检查"}},enabled=!busy){Text("立即备份")}
                                }
                            }
                            removeId?.let{id->
                                AlertDialog(onDismissRequest={removeId=null},title={Text("从本机移除服务器？")},text={Text(directories[id].orEmpty())},
                                    confirmButton={TextButton(onClick={operation{connection.remove(id);directories=connection.entries;removeId=null;panel=""}}){Text("移除")}},
                                    dismissButton={TextButton(onClick={removeId=null}){Text("取消")}})
                            }
                        }
                    }
                }
            }
        }
    }
}
@Composable
private fun RemotePicker(
    call:suspend (String,JSONObject)->JSONObject, connection:DeviceConnection, id:String, initial:String,
    done:(String?)->Unit
){
    var path by remember { mutableStateOf(initial) }
    var folders by remember { mutableStateOf(emptyList<String>()) }
    var busy by remember { mutableStateOf(false) }
    var failure by remember { mutableStateOf("") }
    var name by remember { mutableStateOf("") }
    val scope=rememberCoroutineScope()
    fun load(next:String, create:String?=null){
        if(busy)return
        busy=true
        failure=""
        scope.launch{
            try{
                val credentials=connection.credentials(id,call)
                suspend fun request(p:String,n:String?=null)=call("remote_directory",JSONObject()
                    .put("target",credentials).put("path",p).put("create",n))
                val result=request(next,create)
                val listing=if(create==null)result else request(result.getString("path"))
                path=listing.getString("path")
                val items=listing.getJSONArray("folders")
                folders=List(items.length()){items.getString(it)}
                name=""
            }catch(e:CancellationException){throw e}
            catch(e:Exception){failure=userFacingError(e)}
            finally{busy=false}
        }
    }
    LaunchedEffect(Unit){load(initial)}
    androidx.compose.ui.window.Dialog(onDismissRequest={done(null)},properties=androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth=false)){
        Surface(Modifier.fillMaxSize()){
            Column(Modifier.fillMaxSize().systemBarsPadding().imePadding().padding(16.dp),verticalArrangement=Arrangement.spacedBy(8.dp)){
                Row(verticalAlignment=Alignment.CenterVertically){
                    TextButton(onClick={done(null)}){Text("返回")}
                    Text("选择目录",style=MaterialTheme.typography.titleLarge)
                }
                Text(connection.entries[id].orEmpty())
                Row(verticalAlignment=Alignment.CenterVertically){
                    TextButton(onClick={load("/")},enabled=!busy){Text("根目录")}
                    TextButton(onClick={load(path.substringBeforeLast('/').ifEmpty{"/"})},enabled=!busy&&path!="/"){Text("上一级")}
                }
                Text(path, maxLines=3)
                if(busy)LinearProgressIndicator(Modifier.fillMaxWidth())
                if(failure.isNotEmpty())Text(failure,color=MaterialTheme.colorScheme.error)
                androidx.compose.foundation.lazy.LazyColumn(Modifier.weight(1f).fillMaxWidth()){
                    items(folders.size){i->
                        Row(Modifier.fillMaxWidth().clickable(enabled=!busy){load(path.trimEnd('/')+"/"+folders[i])}.padding(vertical=15.dp)){
                            Text(folders[i],Modifier.weight(1f))
                            Text("›")
                        }
                        HorizontalDivider()
                    }
                    if(folders.isEmpty()&&!busy&&failure.isEmpty())item{Text("此文件夹为空")}
                }
                Row(verticalAlignment=Alignment.CenterVertically,horizontalArrangement=Arrangement.spacedBy(8.dp)){
                    OutlinedTextField(name,{name=it},Modifier.weight(1f),label={Text("文件夹名称")},singleLine=true)
                    TextButton(enabled=!busy&&name.isNotBlank(),onClick={load(path,name)}){Text("新建并进入")}
                }
                Button(onClick={done(path)},enabled=!busy&&path.isNotEmpty()&&failure.isEmpty(),modifier=Modifier.fillMaxWidth()){Text("使用此目录")}
            }
        }
    }
}

@Composable
private fun ScheduleChoice(title:String, selected:Int, options:List<Int>, change:(Int)->Unit){
    var expanded by remember {mutableStateOf(false)}
    Row(verticalAlignment=Alignment.CenterVertically){
        Text(title,Modifier.weight(1f))
        Box{
            TextButton(onClick={expanded=true}){Text("$selected  ▾")}
            DropdownMenu(expanded,{expanded=false}){
                options.forEach{ n->DropdownMenuItem(text={Text(n.toString())},onClick={change(n);expanded=false})}
            }
        }
    }
}
