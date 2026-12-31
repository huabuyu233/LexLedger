package app.lexledger.android

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import org.json.JSONObject
import java.security.KeyStore
import java.text.DateFormat
import java.util.Date
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** All books share the one active directory. Credentials never enter the book DB. */
class DeviceConnection(context: Context) {
    private companion object {
        val renewal = Mutex()
        val writeLock = Any()
    }
    private val prefs = context.getSharedPreferences("device_sync", Context.MODE_PRIVATE)
    private val alias = "lexledger.sync.v1"
    val entries: Map<String, String> get() = buildMap {
        if (prefs.contains("target")) put("legacy", "原有连接")
        prefs.all.filterKeys { it.startsWith("label.") }.forEach { (k, v) ->
            put(k.removePrefix("label."), v.toString())
        }
    }
    val active get() = prefs.getString("active", if (prefs.contains("target")) "legacy" else "") ?: ""
    val saved get() = active.isNotEmpty()
    val audioId: String get() = prefs.getString("audio.id", "") ?: ""
    val audioDirectory: String get() = if (audioId.isEmpty()) "" else prefs.getString("audio.directory", "") ?: ""
    private fun field(key: String, id: String) = if (id == "legacy") key else "$key.$id"
    val hours get() = prefs.getInt("hours",24)
    val keep get() = prefs.getInt("keep",30)
    fun path(id:String, backup:Boolean) = prefs.getString((if(backup) "backup." else "sync.")+id,null)
    val backups get() = entries.keys.filter { path(it,true)!=null }
    fun status(id:String) = prefs.getString("status.$id",null)
    fun configure(id:String, syncPath:String?) {
        require(id.isEmpty() || entries.containsKey(id))
        val update=prefs.edit().putString("active",id)
        if(id.isNotEmpty()) update.putString("sync.$id",syncPath)
        check(update.commit())
    }
    fun saveAudio(id:String, directory:String) {
        require(id.isEmpty() || entries.containsKey(id))
        require(id.isEmpty() || directory.isNotBlank())
        val update=prefs.edit()
        if(id.isEmpty()) update.remove("audio.id").remove("audio.directory")
        else update.putString("audio.id",id).putString("audio.directory",directory.trim())
        check(update.commit())
    }
    fun schedule(selected:Map<String,String>, interval:Int, count:Int){
        val update=prefs.edit().putInt("hours",interval).putInt("keep",count)
        entries.keys.forEach { update.putString("backup.$it",selected[it]) }
        check(update.commit())
    }
    private val backing = java.util.concurrent.atomic.AtomicBoolean()
    suspend fun backup(call:suspend (String,JSONObject)->JSONObject, force:Boolean=false){
        if(!backing.compareAndSet(false,true)) return
        try{
            for(id in backups){
                val path=path(id,true) ?: continue
                val result=try {
                    val target=credentials(id,call)
                    val reply=call("cloud_backup",JSONObject().put("target",target).put("directory",path)
                        .put("intervalHours",hours).put("keep",keep).put("force",force))
                    "上次备份 "+DateFormat.getDateTimeInstance().format(Date(reply.getLong("lastMs"))) +
                        if(reply.optInt("cleanupPending")>0)" · 部分旧备份未清理" else ""
                } catch(e:kotlinx.coroutines.CancellationException){ throw e }
                catch(e:Exception){"备份失败，请检查目录和权限，将自动重试"}
                prefs.edit().putString("status.$id",result).apply()
            }
        }finally{ backing.set(false) }
    }

    private fun keys() = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    private fun encrypt(target:JSONObject,id:String,update:android.content.SharedPreferences.Editor) {
        val key = keys().getKey(alias, null) as? SecretKey ?: KeyGenerator
            .getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply {
                init(KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                    .setKeySize(256)
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                    .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                    .build())
            }.generateKey()
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, key)
        val encrypted = cipher.doFinal(target.toString().toByteArray())
        update.putString(field("iv", id), Base64.encodeToString(cipher.iv, Base64.NO_WRAP))
            .putString(field("target", id), Base64.encodeToString(encrypted, Base64.NO_WRAP))
    }

    fun save(target: JSONObject, name: String, replace:String?=null) = synchronized(writeLock) {
        val id = replace ?: java.util.UUID.randomUUID().toString()
        require(replace == null || (replace != active && replace !in backups && replace != audioId))
        val protocol = when(target.getString("type")){
            "webdav" -> "WebDAV"
            "jianguoyun" -> "坚果云"
            "onedrive" -> "OneDrive"
            "sftp" -> "SFTP"
            else -> error("Unsupported server")
        }
        val label = "$protocol · " + name.trim().ifEmpty { id.take(6) }
        val update=prefs.edit().putString("sync.$id","").putString("label.$id", label)
        encrypt(target,id,update)
        check(update.commit())
    }

    // Keep automatic token rotation separate from replacing or selecting a server.
    suspend fun credentials(id:String, call:suspend (String,JSONObject)->JSONObject): JSONObject =
        withContext(Dispatchers.IO) {
            val current = read(id)
            if (current.optString("type") != "onedrive" ||
                current.optLong("expiresAt") > System.currentTimeMillis() + 120_000) return@withContext current
            renewal.withLock {
                val before = synchronized(writeLock) { read(id) }
                check(before.optString("rootId") == current.getString("rootId"))
                val result = call("onedrive_refresh", JSONObject().put("target",before))
                val next = result.optJSONObject("target") ?: return@withLock before
                synchronized(writeLock) {
                    check(read(id).getString("refreshToken") == before.getString("refreshToken"))
                    val update = prefs.edit()
                    encrypt(next,id,update)
                    check(update.commit())
                }
                next
            }
        }

    fun read(id:String=active): JSONObject {
        check(id.isNotEmpty())
        val key = keys().getKey(alias, null) as SecretKey
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        val iv = Base64.decode(prefs.getString(field("iv", id), null), Base64.NO_WRAP)
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, iv))
        val encrypted = Base64.decode(prefs.getString(field("target", id), null), Base64.NO_WRAP)
        return JSONObject(String(cipher.doFinal(encrypted), Charsets.UTF_8))
    }

    fun remove(id:String) = synchronized(writeLock) {
        require(active!=id && id !in backups && audioId!=id)
        check(prefs.edit().remove(field("target", id)).remove(field("iv", id))
            .remove("label.$id").remove("sync.$id").remove("status.$id").commit())
        if (entries.isEmpty()) keys().deleteEntry(alias)
    }
}

data class SyncDialogState(
    val busy: Boolean = false,
    val prompt: JSONObject? = null,
    val message: String? = null,
)

@Composable
fun SyncDialog(state: SyncDialogState, vm: LedgerViewModel) {
    val prompt = state.prompt
    val conflicts = prompt?.optInt("conflicts") ?: 0
    AlertDialog(
        onDismissRequest = vm::dismissSync,
        title = {
            Text(when {
                state.busy -> "正在校验云端存档…"
                conflicts > 0 -> "选择要保留的记录"
                prompt != null -> "上传本地改动？"
                else -> "云同步"
            })
        },
        text = {
            Column(
                Modifier.fillMaxWidth().verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                if (state.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                state.message?.let { Text(it) }
                if (prompt != null) {
                    val empty = prompt.optBoolean("emptyCloud")
                    val format = DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.MEDIUM)
                    Text(when {
                        conflicts > 0 -> "两端有 ${conflicts} 项冲突。选择的版本将替换另一端的冲突项。"
                        empty -> "云端还没有存档。确认后将上传本机词书和学习记录。"
                        prompt.getInt("cloudChanges") > 0 -> "两端改动可以合并。确认后会下载云端改动并上传本地改动。"
                        else -> "本机有尚未上传的改动。"
                    })
                    for ((side, label) in listOf("local" to "本地", "cloud" to "云端")) {
                        val newer = if (prompt.optString("newer") == side) "（较新）" else ""
                        val time = prompt.optNullableLong("${side}ModifiedMs")?.let { format.format(Date(it)) } ?: "时间未知"
                        val value = if (empty && side == "cloud") "暂无存档" else "$time · ${prompt.getInt("${side}Changes")} 项"
                        Text("$label$newer  $value", color = LedgerMuted)
                    }
                    if (conflicts > 0) Text("使用云端时，其余本地改动暂不上传。")
                }
            }
        },
        confirmButton = {
            if (!state.busy) {
                Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    if (prompt != null) {
                        if (conflicts > 0) Button(onClick = { vm.resolveSync("cloud") }) { Text("使用云端") }
                        Button(onClick = { vm.resolveSync("local") }) {
                            Text(if (conflicts > 0) "保留本地并上传" else "确认上传")
                        }
                    }
                    TextButton(onClick = vm::dismissSync) { Text(if (prompt == null) "关闭" else "暂不同步") }
                }
            }
        },
    )
}
