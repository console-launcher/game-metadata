// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package gamemeta

import java.io.File
import java.nio.file.Files
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/** Folder search over real temporary folders of empty, made-up files. */
class GameFinderTest {
    private val volume = Files.createTempDirectory("volume").toFile()

    @AfterTest fun cleanUp() { volume.deleteRecursively() }

    private fun file(path: String) {
        val f = File(volume, path)
        f.parentFile.mkdirs()
        f.writeText("x")
    }

    private fun rel(path: String) = path.removePrefix(volume.path).trimStart('/')

    private fun find(
        parallelism: Int = GameFinder.DEFAULT_PARALLELISM,
        hints: List<SystemHint> = emptyList(),
        lister: (File) -> Array<File>? = File::listFiles,
    ) = GameFinder.find(listOf(volume), hints, parallelism, lister = lister)

    @Test
    fun `a library of platform folders is one root holding them, each with its system`() {
        file("Roms/GBA/a.gba"); file("Roms/NDS/b.nds"); file("Roms/Notes/readme.txt"); file("Android/data/x/y.gba")

        val roots = find()

        assertEquals(listOf("Roms"), roots.map { rel(it.path) })
        assertEquals(listOf("Roms/GBA" to "gba", "Roms/NDS" to "nds"), roots.single().folders.map { rel(it.path) to it.system })
        assertEquals(listOf("gba", "nds"), roots.single().systems)
    }

    @Test
    fun `games in per game folders under a folder named for a system make that folder the root`() {
        file("PS2/Game One/one.iso"); file("PS2/Game Two/two.iso"); file("Downloads/a.zip"); file("Downloads/b.zip")

        assertEquals(listOf("PS2"), find().map { rel(it.path) })
    }

    @Test
    fun `hints add a system`() {
        file("Lib/a.xyz")
        file("Thing/b.zip")

        val roots = find(hints = listOf(SystemHint("oddbox", listOf("xyz")), SystemHint("retro", folders = listOf("Thing"))))

        assertEquals(listOf("Lib" to "oddbox", "Thing" to "retro"), roots.map { rel(it.path) to it.folders.single().system })
    }

    @Test
    fun `the same tree gives the same roots however many folders are listed at once`() {
        for (platform in listOf("GBA", "NDS", "SNES")) for (i in 1..4) file("Roms/$platform/Game $i/g.${if (platform == "GBA") "gba" else if (platform == "NDS") "nds" else "sfc"}")
        file("Roms/Notes/readme.txt"); file("Other/Deep/er/est/x.nes"); file("Android/data/x/y.gba")

        val one = find(parallelism = 1)
        val many = find(parallelism = 16)

        assertEquals(one, many)
        assertEquals(listOf("Other/Deep/er/est", "Roms/GBA", "Roms/NDS", "Roms/SNES"), one.map { rel(it.path) })
    }

    @Test
    fun `a slow folder does not hold back the folders below its siblings`() {
        file("slow/a.gba")
        file("chain/b/c/d/GBA/a.gba")
        val chainReached = CountDownLatch(1)
        val slowSawChain = AtomicBoolean(false)
        val lister: (File) -> Array<File>? = { dir ->
            if (dir.name == "d") chainReached.countDown()
            // Held until the chain four levels down was listed; a walk that waits for each level to finish never gets there.
            if (dir.name == "slow") slowSawChain.set(chainReached.await(3, TimeUnit.SECONDS))
            dir.listFiles()
        }

        val roots = find(lister = lister)

        assertTrue(slowSawChain.get())
        assertEquals(listOf("chain/b/c/d/GBA", "slow"), roots.map { rel(it.path) }.sorted())
    }

    @Test
    fun `a folder that cannot be listed is skipped and the rest are still found`() {
        file("locked/a.gba"); file("broken/a.gba"); file("GBA/a.gba")
        val lister: (File) -> Array<File>? = { dir ->
            when (dir.name) {
                "locked" -> null
                "broken" -> throw SecurityException("denied")
                else -> dir.listFiles()
            }
        }

        assertEquals(listOf("GBA"), find(lister = lister).map { rel(it.path) })
    }

    @Test
    fun `an empty, missing or no volume finds nothing and does not throw`() {
        assertEquals(emptyList(), find())
        assertEquals(emptyList(), GameFinder.find(listOf(File(volume, "gone"))))
        assertEquals(emptyList(), GameFinder.find(emptyList()))
    }

    @Test
    fun `a search never changes the tree`() {
        file("Roms/GBA/a.gba"); file("Roms/NDS/b.nds"); file("Emu/system/boot.gba")
        fun snapshot() = volume.walkTopDown().map { it.relativeTo(volume).path to (if (it.isFile) it.length() else -1L) }.toSet()
        val before = snapshot()

        find()

        assertEquals(before, snapshot())
    }
}
