package app.sift.android.ui.onboarding

import java.io.File

data class FolderVerdict(
    val blocked: String? = null,
    val warning: String? = null,
    val existingLibrary: Boolean = false,
    val isVolumeRoot: Boolean = false,
)

object FolderGuard {
    private val managedTrees = setOf("dates", "anyfiles", "trash")

    fun evaluate(
        folder: File,
        volumeRoot: File,
        privateRoots: List<File>,
    ): FolderVerdict {
        val path = runCatching { folder.canonicalFile }.getOrElse { folder.absoluteFile }
        val root = runCatching { volumeRoot.canonicalFile }.getOrElse { volumeRoot.absoluteFile }
        val lower = path.path.lowercase()
        if (lower.contains("/android/data") || lower.contains("/android/obb") ||
            privateRoots.any { rootFolder ->
                val resolved: File = runCatching { rootFolder.canonicalFile }.getOrElse { rootFolder }
                path.startsWith(resolved)
            }
        ) {
            return FolderVerdict(blocked = "Android app and system folders cannot be libraries.")
        }
        if (insideManagedTree(path)) {
            return FolderVerdict(blocked = "Choose a folder outside the managed folders.")
        }
        if (path == root) {
            return FolderVerdict(
                warning = "This scans the whole storage. Sorted photos go into year and month folders here. A smaller folder is faster.",
                isVolumeRoot = true,
            )
        }
        var ancestor: File? = path.parentFile
        while (ancestor != null && ancestor != root.parentFile) {
            if (File(ancestor, ".sift/library.json").isFile || File(ancestor, "Sift/.sift/library.json").isFile) {
                return FolderVerdict(warning = "This folder is inside another library.", existingLibrary = false)
            }
            ancestor = ancestor.parentFile
        }
        val existing = File(path, ".sift/library.json").isFile || File(path, "Sift/.sift/library.json").isFile
        return FolderVerdict(existingLibrary = existing)
    }

    private fun insideManagedTree(path: File): Boolean {
        val parts = path.path.split(File.separatorChar).filter { it.isNotEmpty() }
        for ((index, part) in parts.withIndex()) {
            if (part.equals(".sift", ignoreCase = true)) return true
            if (part.equals("Sift", ignoreCase = true)) {
                val next = parts.getOrNull(index + 1)?.lowercase()
                if (next == ".sift" || next in managedTrees) return true
            }
        }
        return false
    }
}
