package org.kfil.android

import android.app.Activity
import android.content.ContentUris
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.MediaMetadataRetriever
import android.media.ThumbnailUtils
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.provider.Settings
import android.util.LruCache
import android.util.Size
import android.webkit.MimeTypeMap
import androidx.core.content.FileProvider
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date

object Files {
    fun hasAccess(ctx: Context): Boolean = if (Build.VERSION.SDK_INT >= 30) Environment.isExternalStorageManager() else
        ctx.checkSelfPermission(android.Manifest.permission.READ_EXTERNAL_STORAGE) == android.content.pm.PackageManager.PERMISSION_GRANTED

    fun accessIntent(ctx: Context): Intent? = if (Build.VERSION.SDK_INT >= 30)
        Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:" + ctx.packageName)) else null

    fun treeToPath(uri: Uri): String? {
        val id = runCatching { DocumentsContract.getTreeDocumentId(uri) }.getOrNull() ?: return null
        val vol = id.substringBefore(':')
        val rel = id.substringAfter(':', "")
        val base = if (vol.equals("primary", true)) Environment.getExternalStorageDirectory().path else "/storage/$vol"
        return if (rel.isEmpty()) base else "$base/$rel"
    }

    fun mime(path: String): String = MimeTypeMap.getSingleton().getMimeTypeFromExtension(path.substringAfterLast('.', "").lowercase()) ?: "*/*"

    fun open(ctx: Context, path: String) {
        val uri = FileProvider.getUriForFile(ctx, ctx.packageName + ".files", File(path))
        runCatching {
            ctx.startActivity(Intent(Intent.ACTION_VIEW).setDataAndType(uri, mime(path)).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK))
        }
    }

    fun mediaUri(ctx: Context, path: String): Uri? = runCatching {
        val col = MediaStore.Files.getContentUri("external")
        ctx.contentResolver.query(col, arrayOf(MediaStore.Files.FileColumns._ID, MediaStore.Files.FileColumns.MEDIA_TYPE), MediaStore.Files.FileColumns.DATA + "=?", arrayOf(path), null)?.use { c ->
            if (!c.moveToFirst()) return@use null
            val id = c.getLong(0)
            val base = when (c.getInt(1)) {
                MediaStore.Files.FileColumns.MEDIA_TYPE_IMAGE -> MediaStore.Images.Media.EXTERNAL_CONTENT_URI
                MediaStore.Files.FileColumns.MEDIA_TYPE_AUDIO -> MediaStore.Audio.Media.EXTERNAL_CONTENT_URI
                MediaStore.Files.FileColumns.MEDIA_TYPE_VIDEO -> MediaStore.Video.Media.EXTERNAL_CONTENT_URI
                else -> null
            }
            base?.let { ContentUris.withAppendedId(it, id) }
        }
    }.getOrNull()

    fun trashRequest(ctx: Context, uris: List<Uri>) = if (Build.VERSION.SDK_INT >= 30) runCatching { MediaStore.createTrashRequest(ctx.contentResolver, uris, true) }.getOrNull() else null

    fun quarantine(ctx: Context, batch: Long, path: String): Boolean {
        val f = File(path)
        if (!f.exists()) return true
        val q = File(Environment.getExternalStorageDirectory(), ".kfil-trash/" + SimpleDateFormat("yyyyMMdd").format(Date()))
        val t = File(q, path.removePrefix(Environment.getExternalStorageDirectory().path).trimStart('/'))
        t.parentFile?.mkdirs()
        val ok = f.renameTo(t) || runCatching { f.copyTo(t, true); f.delete() }.getOrDefault(false)
        if (ok) org.kfil.shared.Quarantine.record(ctx.filesDir, batch, path, t.path)
        return ok
    }

    private val thumbs = object : LruCache<String, Bitmap>(48 * 1024 * 1024) {
        override fun sizeOf(key: String, value: Bitmap) = value.byteCount
    }

    fun thumb(path: String, kind: String): Bitmap? {
        thumbs.get(path)?.let { return it }
        val b = runCatching {
            val f = File(path)
            when {
                kind == "image" && Build.VERSION.SDK_INT >= 29 -> ThumbnailUtils.createImageThumbnail(f, Size(320, 320), null)
                kind == "image" -> {
                    val o = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                    BitmapFactory.decodeFile(path, o)
                    var s = 1
                    while (minOf(o.outWidth, o.outHeight) / (s * 2) >= 320) s *= 2
                    BitmapFactory.decodeFile(path, BitmapFactory.Options().apply { inSampleSize = s })
                }
                kind == "video" && Build.VERSION.SDK_INT >= 29 -> ThumbnailUtils.createVideoThumbnail(f, Size(320, 320), null)
                kind == "video" -> MediaMetadataRetriever().let { r -> try { r.setDataSource(path); r.frameAtTime } finally { r.release() } }
                kind == "audio" -> MediaMetadataRetriever().let { r -> try { r.setDataSource(path); r.embeddedPicture?.let { BitmapFactory.decodeByteArray(it, 0, it.size) } } finally { r.release() } }
                else -> null
            }
        }.getOrNull()
        if (b != null) thumbs.put(path, b)
        return b
    }

    fun pendingTrash(a: Activity): Boolean = Build.VERSION.SDK_INT >= 30
}
