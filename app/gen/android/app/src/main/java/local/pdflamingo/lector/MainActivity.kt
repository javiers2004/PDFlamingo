// Generado desde tiendas/plantillas/android. No lo cambies aquí: «cargo run -p tiendas -- aplicar» lo sobrescribe.
package local.pdflamingo.lector

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ContentValues
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.Environment
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.view.View
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.content.IntentCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import java.io.File
import org.json.JSONArray

class MainActivity : TauriActivity() {
    private var web: WebView? = null
    private val recibidos = mutableListOf<String>()
    private var copias: Thread? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        // Desde Android 15 la ventana ocupa toda la pantalla: se deja sitio a las barras, a la muesca y al teclado.
        ViewCompat.setOnApplyWindowInsetsListener(findViewById<View>(android.R.id.content)) { v, i ->
            val b = i.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime())
            v.setPadding(b.left, b.top, b.right, b.bottom)
            WindowInsetsCompat.CONSUMED
        }
        if (savedInstanceState == null) {
            // Copias y fotos de la vez anterior: ya están en los documentos o se descartaron.
            File(cacheDir, "recibidos").deleteRecursively()
            getExternalFilesDir(Environment.DIRECTORY_PICTURES)?.deleteRecursively()
            recibir(intent)
        }
    }

    override fun onWebViewCreate(webView: WebView) {
        web = webView
        webView.addJavascriptInterface(Puente(), "Puente")
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        recibir(intent)
    }

    /** Copia lo que otra aplicación abre o comparte: el permiso para leerlo caduca, y el motor necesita archivos. */
    private fun recibir(intent: Intent?) {
        val uris: List<Uri> = when (intent?.action) {
            Intent.ACTION_VIEW -> listOfNotNull(intent.data)
            Intent.ACTION_SEND -> listOfNotNull(IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java))
            Intent.ACTION_SEND_MULTIPLE -> IntentCompat.getParcelableArrayListExtra(intent, Intent.EXTRA_STREAM, Uri::class.java).orEmpty()
            else -> emptyList()
        }.filter { it.scheme == "content" }
        if (uris.isEmpty()) return
        val anterior = copias
        copias = Thread {
            anterior?.join()
            for (u in uris) copiar(u)?.let { synchronized(recibidos) { recibidos.add(it) } }
            runOnUiThread { web?.evaluateJavascript("dispatchEvent(new Event('abrir-archivos'))", null) }
        }.also { it.start() }
    }

    private fun copiar(uri: Uri): String? = runCatching {
        val nombre = contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { c -> if (c.moveToFirst()) c.getString(0) else null }
        val limpio = (nombre ?: "documento.pdf").replace(Regex("[/\\\\:*?\"<>|\\p{Cntrl}]"), "_").trimStart('.').ifBlank { "documento.pdf" }
        val base = File(cacheDir, "recibidos").apply { mkdirs() }
        val destino = File(File(base, System.nanoTime().toString()).apply { mkdirs() }, limpio)
        contentResolver.openInputStream(uri)!!.use { e -> destino.outputStream().use { e.copyTo(it) } }
        destino.path
    }.getOrNull()

    /** Lo que la interfaz necesita del sistema. Está en la ventana de la aplicación, que solo carga sus propias páginas. */
    inner class Puente {
        /** Copia un resultado a Descargas. Devuelve su dirección o un texto vacío. */
        @JavascriptInterface
        fun guardar(ruta: String, mime: String): String = runCatching {
            val f = File(ruta).canonicalFile
            require(f.path.startsWith(cacheDir.canonicalPath + File.separator))
            val datos = ContentValues().apply {
                put(MediaStore.Downloads.DISPLAY_NAME, f.name)
                put(MediaStore.Downloads.MIME_TYPE, mime)
                put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/PDFlamingo")
                put(MediaStore.Downloads.IS_PENDING, 1)
            }
            val uri = contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, datos)!!
            try {
                contentResolver.openOutputStream(uri)!!.use { s -> f.inputStream().use { it.copyTo(s) } }
                contentResolver.update(uri, ContentValues().apply { put(MediaStore.Downloads.IS_PENDING, 0) }, null, null)
            } catch (e: Exception) {
                contentResolver.delete(uri, null, null)
                throw e
            }
            uri.toString()
        }.getOrDefault("")

        @JavascriptInterface
        fun abrir(uri: String, mime: String): Boolean = try {
            startActivity(Intent(Intent.ACTION_VIEW).setDataAndType(Uri.parse(uri), mime).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK))
            true
        } catch (e: ActivityNotFoundException) {
            false
        } catch (e: SecurityException) {
            false
        }

        @JavascriptInterface
        fun compartir(uris: String, mime: String) {
            val j = JSONArray(uris)
            val l = ArrayList((0 until j.length()).map { Uri.parse(j.getString(it)) })
            if (l.isEmpty()) return
            val i = if (l.size == 1) Intent(Intent.ACTION_SEND).putExtra(Intent.EXTRA_STREAM, l[0]) else Intent(Intent.ACTION_SEND_MULTIPLE).putParcelableArrayListExtra(Intent.EXTRA_STREAM, l)
            i.type = mime
            i.clipData = ClipData.newRawUri(null, l[0]).apply { l.drop(1).forEach { addItem(ClipData.Item(it)) } }
            i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            startActivity(Intent.createChooser(i, null))
        }

        /** Archivos que ha pedido abrir otra aplicación. Espera a que terminen de copiarse. */
        @JavascriptInterface
        fun pendientes(): String {
            copias?.join()
            return synchronized(recibidos) { JSONArray(recibidos).toString().also { recibidos.clear() } }
        }

        @JavascriptInterface
        fun salir() = runOnUiThread { moveTaskToBack(true) }
    }
}
