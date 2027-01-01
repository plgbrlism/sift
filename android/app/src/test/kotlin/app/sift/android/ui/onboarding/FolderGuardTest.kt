package app.sift.android.ui.onboarding

import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

class FolderGuardTest {
    @get:Rule
    val temp = TemporaryFolder()

    @Test
    fun blocksAndroidDataAndManagedSiftTrees() {
        val root = temp.newFolder("storage")
        val data = File(root, "Android/data/app").apply { mkdirs() }
        val managed = File(root, "Pictures/Sift/Dates/2026-01").apply { mkdirs() }
        assertNotNull(FolderGuard.evaluate(data, root, emptyList()).blocked)
        assertNotNull(FolderGuard.evaluate(managed, root, emptyList()).blocked)
    }

    @Test
    fun flagsVolumeRootAndExistingLibraryWithoutBlockingNormalFolder() {
        val root = temp.newFolder("storage")
        val normal = File(root, "Pictures").apply { mkdirs() }
        val existing = File(root, "Camera").apply { mkdirs() }
        File(existing, ".sift").mkdirs()
        File(existing, ".sift/library.json").writeText("{}")

        assertTrue(FolderGuard.evaluate(root, root, emptyList()).isVolumeRoot)
        assertTrue(FolderGuard.evaluate(existing, root, emptyList()).existingLibrary)
        val verdict = FolderGuard.evaluate(normal, root, emptyList())
        assertNull(verdict.blocked)
        assertNull(verdict.warning)
    }
}
