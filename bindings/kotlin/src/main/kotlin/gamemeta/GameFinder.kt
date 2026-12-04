// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package gamemeta

import java.io.File
import java.io.IOException
import java.util.concurrent.Executors
import java.util.concurrent.LinkedBlockingQueue

/** A game folder inside a [FoundRoot]: its [path] and the [system] id (`gba`, `ps2`, a hint's key) when the evidence names one. */
data class FoundFolder(val path: String, val system: String?)

/**
 * A place to offer as a library: the root itself or its direct children that hold games ([folders], sorted by path), and the
 * distinct [systems] among them (sorted).
 */
data class FoundRoot(val path: String, val folders: List<FoundFolder>, val systems: List<String>)

/**
 * More evidence for [GameFinder.find]: a system the caller knows, with the [extensions] its games use (no dot) and the [folders]
 * names that stand for it. A [system] that is the id of a built-in system adds to it; any other key is a new system.
 */
data class SystemHint(val system: String, val extensions: List<String> = emptyList(), val folders: List<String> = emptyList())

/**
 * Finds the folders that hold games on a disk, read-only: a folder counts when it holds a file only one system uses (`.gba`), or
 * files several systems share (`.zip`, `.iso`) while it or a folder above it is named for a system. Emulator data, hidden folders,
 * Android's per-app and media folders are never entered. The rules live in the native library (`gamemeta_core::find`); this class
 * only lists folders, in parallel, which is where the time goes on a phone.
 *
 * Needs the files to be readable: on Android 11 and later that is All files access.
 */
object GameFinder {
    /** Folders listed at once, unless [find] is told otherwise. */
    const val DEFAULT_PARALLELISM = 8

    /**
     * The roots under the mounted [volumes]. [lister] lists a folder (`null` when it cannot be read; the default is
     * [File.listFiles]); [hints] add systems beyond the built-in ones; [maxDepth] and [maxDirs] cap the walk (0 keeps the
     * native default: 6 levels, 100000 folders). Blocks the calling thread until the walk is over; call it off the main thread.
     * Interrupting the thread ends the walk and throws [InterruptedException].
     */
    fun find(
        volumes: List<File>,
        hints: List<SystemHint> = emptyList(),
        parallelism: Int = DEFAULT_PARALLELISM,
        maxDepth: Int = 0,
        maxDirs: Int = 0,
        lister: (File) -> Array<File>? = File::listFiles,
    ): List<FoundRoot> {
        require(parallelism >= 1) { "parallelism must be at least 1" }
        val usable = volumes.map { it.path }.filter { it.isNotEmpty() && '\n' !in it }
        if (usable.isEmpty()) return emptyList()
        val handle = GameMeta.findNew(usable.joinToString("\n"), encodeHints(hints), maxDepth, maxDirs)
        if (handle == 0L) throw IOException("game-metadata: the search could not start")
        val pool = Executors.newFixedThreadPool(parallelism) { r -> Thread(r, "game-finder").apply { isDaemon = true } }
        try {
            val answers = LinkedBlockingQueue<Pair<String, String?>>()
            var waiting = 0
            while (true) {
                val requests = GameMeta.findRequests(handle).orEmpty()
                for (dir in requests.split('\n').filter { it.isNotEmpty() }) {
                    waiting++
                    pool.execute { answers.put(dir to listing(File(dir), lister)) }
                }
                if (waiting == 0) break
                val (dir, text) = answers.take()
                waiting--
                GameMeta.findFeed(handle, dir, text)
            }
            return decode(GameMeta.findFinish(handle) ?: throw IOException("game-metadata: the search failed"))
        } finally {
            pool.shutdownNow()
            GameMeta.findFree(handle)
        }
    }

    /** The folder as the native search reads it: names one per line, sub-folders ending in `/`; null when it cannot be listed. */
    private fun listing(dir: File, lister: (File) -> Array<File>?): String? {
        val children = try {
            lister(dir)
        } catch (e: SecurityException) {
            null
        } catch (e: IOException) {
            null
        } ?: return null
        val text = StringBuilder()
        for (child in children) {
            val name = child.name
            if (name.isEmpty() || '\n' in name) continue
            text.append(name).append(if (child.isDirectory) "/\n" else "\n")
        }
        return text.toString()
    }

    /** One line per hint: the key, the extensions separated by spaces, then each folder name, all separated by tabs. */
    private fun encodeHints(hints: List<SystemHint>): String? {
        fun clean(s: String) = s.replace('\t', ' ').replace('\n', ' ')
        return hints.filter { it.system.isNotBlank() }.joinToString("\n") { hint ->
            (listOf(clean(hint.system), hint.extensions.joinToString(" ") { clean(it).replace(' ', '_') }) + hint.folders.map(::clean))
                .joinToString("\t")
        }.ifEmpty { null }
    }

    private fun decode(flat: Array<String?>): List<FoundRoot> {
        val roots = ArrayList<FoundRoot>()
        var i = 0
        while (i < flat.size) {
            val path = flat[i]!!
            val systems = flat[i + 1]!!.split(',').filter { it.isNotEmpty() }
            val count = flat[i + 2]!!.toInt()
            i += 3
            val folders = List(count) { FoundFolder(flat[i + 2 * it]!!, flat[i + 2 * it + 1]) }
            i += 2 * count
            roots.add(FoundRoot(path, folders, systems))
        }
        return roots
    }
}
