@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import app.sift.android.data.ActiveSift
import app.sift.android.data.BridgeException
import app.sift.android.data.friendlyMessage
import app.sift.android.ui.about.AboutScreen
import app.sift.android.data.ApplyUiState
import app.sift.android.data.JobProgress
import app.sift.android.data.NativeSiftRepository
import app.sift.android.data.SiftJobBus
import app.sift.android.data.SiftJobService
import app.sift.android.ui.components.PillNavBar
import app.sift.android.ui.components.PillNavItem
import app.sift.android.ui.components.ScreenHeader
import app.sift.android.ui.components.SiftLoading
import app.sift.android.ui.history.HistoryScreen
import app.sift.android.ui.history.OperationDetailScreen
import app.sift.android.ui.history.UndoPlanScreen
import app.sift.android.ui.library.LibraryHomeScreen
import app.sift.android.ui.library.SorterViewState
import app.sift.android.ui.misc.MiscScreen
import app.sift.android.ui.duplicates.DuplicateCleanResultScreen
import app.sift.android.ui.duplicates.DuplicateReviewScreen
import app.sift.android.ui.model.ArchivedDeletePreviewUi
import app.sift.android.ui.model.HistoryFilter
import app.sift.android.ui.model.HistoryOperationUi
import app.sift.android.ui.model.HistoryPageUi
import app.sift.android.ui.model.EmptyDirsUi
import app.sift.android.ui.model.LibraryChoiceUi
import app.sift.android.ui.model.OperationDetailUi
import app.sift.android.ui.model.PlanEdit
import app.sift.android.ui.model.PlanGroupUi
import app.sift.android.ui.model.CleanResultUi
import app.sift.android.ui.model.PlanSummaryUi
import app.sift.android.ui.model.DuplicateGroupUi
import app.sift.android.ui.model.DuplicatePlanUi
import app.sift.android.ui.model.ReviewState
import app.sift.android.ui.model.TrashPageUi
import app.sift.android.ui.model.UndoPlanUi
import app.sift.android.ui.onboarding.FolderBrowserScreen
import app.sift.android.ui.onboarding.OnboardingScreen
import app.sift.android.ui.plan.ApplyScreen
import app.sift.android.ui.plan.PlanReviewScreen
import app.sift.android.ui.settings.SettingsScreen
import app.sift.android.ui.theme.SiftTheme
import app.sift.android.ui.theme.SiftThemePreferences
import app.sift.android.ui.theme.readThemePreferences
import app.sift.android.ui.theme.writeThemePreferences
import app.sift.android.ui.trash.TrashScreen
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.flow.MutableStateFlow
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone

private enum class RootTab { Sort, History, Misc, Settings }

private sealed interface AppScreen {
    data object Onboarding : AppScreen
    data class Main(val tab: RootTab) : AppScreen
    data object Plan : AppScreen
    data object LoadingPlan : AppScreen
    data object Apply : AppScreen
    data class HistoryDetail(val operationId: String) : AppScreen
    data object Undo : AppScreen
    data object Trash : AppScreen
    data object Duplicates : AppScreen
    data class CleanResult(val result: CleanResultUi) : AppScreen
    data object About : AppScreen
}

@Composable
fun SiftRoot() {
    val context = LocalContext.current
    val prefs = remember { context.getSharedPreferences("sift", Context.MODE_PRIVATE) }
    val scope = rememberCoroutineScope()
    var screen by remember { mutableStateOf<AppScreen>(AppScreen.Onboarding) }
    var repository by remember { mutableStateOf<NativeSiftRepository?>(null) }
    var library by remember { mutableStateOf<app.sift.android.ui.model.LibrarySummary?>(null) }
    var dateRule by remember { mutableStateOf(prefs.getString("date_rule", "week") ?: "week") }
    var includeAllFiles by remember { mutableStateOf(prefs.getBoolean("include_all_files", false)) }
    var planSummary by remember { mutableStateOf<PlanSummaryUi?>(null) }
    var groups by remember { mutableStateOf<List<PlanGroupUi>>(emptyList()) }
    var editMessage by remember { mutableStateOf<String?>(null) }
    var editError by remember { mutableStateOf<String?>(null) }
    var historyFilter by remember { mutableStateOf(HistoryFilter.All) }
    var refreshTick by remember { mutableIntStateOf(0) }
    var onboardingError by remember { mutableStateOf<String?>(null) }
    var loadingMessage by remember { mutableStateOf("Opening library") }
    var undoPlan by remember { mutableStateOf<UndoPlanUi?>(null) }
    var undoResult by remember { mutableStateOf<String?>(null) }
    var pendingPlanId by remember { mutableStateOf<String?>(null) }
    var hasFileAccess by remember { mutableStateOf(Environment.isExternalStorageManager()) }
    var selectedPath by remember { mutableStateOf<String?>(null) }
    var ready by remember { mutableStateOf(false) }
    var scanning by remember { mutableStateOf(false) }
    var loadingStopping by remember { mutableStateOf(false) }
    var busyActions by remember { mutableStateOf(setOf<String>()) }
    var browsingLibrary by remember { mutableStateOf(false) }
    var openToken by remember { mutableIntStateOf(0) }
    var recentRoots by remember {
        mutableStateOf(
            prefs.getString("recent_roots", null)
                ?.split('\n')
                ?.filter { it.isNotBlank() }
                ?: emptyList(),
        )
    }
    LaunchedEffect(library?.path) {
        val key = library?.path ?: return@LaunchedEffect
        dateRule = prefs.getString("date_rule_$key", "week") ?: "week"
        includeAllFiles = prefs.getBoolean("include_all_files_$key", false)
    }
    var cleanFlow by remember { mutableStateOf(false) }
    var duplicateReturn by remember { mutableStateOf<AppScreen>(AppScreen.Main(RootTab.Misc)) }
    var archiveDeletePreview by remember { mutableStateOf<ArchivedDeletePreviewUi?>(null) }
    val scanProgressFlow = remember { MutableStateFlow<JobProgress?>(null) }
    val scanProgress by scanProgressFlow.collectAsState()
    var themePreferences by remember { mutableStateOf(readThemePreferences(prefs)) }

    fun rememberRoot(root: String) {
        val updated = listOf(root) + recentRoots.filterNot { it == root }
        val capped = updated.take(6)
        recentRoots = capped
        prefs.edit().putString("recent_roots", capped.joinToString("\n")).apply()
    }

    fun openRepository(root: String, onDone: () -> Unit) {
        val token = ++openToken
        scope.launch {
            loadingMessage = "Opening library"
            scanning = true
            scanProgressFlow.value = null
            try {
                val repo = withContext(Dispatchers.IO) {
                    NativeSiftRepository.chooseLibrary(
                        root = root,
                        cacheDir = File(context.cacheDir, "sift").absolutePath,
                        timeZone = TimeZone.getDefault().id,
                    )
                }
                if (token != openToken) return@launch
                repository = repo
                ActiveSift.repository = repo
                SiftJobBus.repository = repo
                library = repo.library()
                prefs.edit().putString("root", root).apply()
                rememberRoot(root)
                planSummary = null
                groups = emptyList()
                editMessage = null
                editError = null
                ready = true
                onDone()
                val cachedCount = prefs.getLong("scan_count_$root", -1L)
                val cachedLabel = prefs.getString("scan_label_$root", null)
                if (cachedCount >= 0 && cachedLabel != null) {
                    repo.seedScanSummary(cachedCount, cachedLabel)
                    withContext(Dispatchers.IO) { repo.reconcileOnly() }
                    if (token != openToken) return@launch
                    library = repo.library()
                    scanning = false
                    refreshTick++
                    return@launch
                }
                val summary = withContext(Dispatchers.IO) {
                    repo.reconcileAndScan { scanProgressFlow.value = it }
                }
                if (token != openToken) return@launch
                library = summary
                saveScanSummary(prefs, root, repo.scannedFileCount)
                scanning = false
                refreshTick++
            } catch (error: Throwable) {
                if (token != openToken) return@launch
                scanning = false
                onboardingError = error.friendlyMessage()
            }
        }
    }

    fun refreshLibrary() {
        val repo = repository ?: return
        if (scanning) return
        scanning = true
        scanProgressFlow.value = null
        scope.launch {
            try {
                val summary = withContext(Dispatchers.IO) {
                    repo.reconcileAndScan { scanProgressFlow.value = it }
                }
                library = summary
                saveScanSummary(prefs, repo.rootPath, repo.scannedFileCount)
            } catch (error: Throwable) {
                if (error is CancellationException) throw error
                onboardingError = error.friendlyMessage()
            } finally {
                scanning = false
                scanProgressFlow.value = null
                refreshTick++
            }
        }
    }

    fun runAction(
        key: String,
        onError: (String) -> Unit = { onboardingError = it },
        block: suspend () -> Unit,
    ) {
        if (key in busyActions) return
        busyActions = busyActions + key
        scope.launch {
            try {
                block()
            } catch (error: Throwable) {
                if (error is CancellationException) throw error
                onError(error.friendlyMessage())
            } finally {
                busyActions = busyActions - key
            }
        }
    }

    fun switchLibrary(path: String) {
        if (path == library?.path) return
        repository?.cancelJob()
        browsingLibrary = false
        scanning = false
        openRepository(path) {
            screen = AppScreen.Main(RootTab.Sort)
        }
    }

    LaunchedEffect(Unit) {
        val saved = prefs.getString("root", null)
        if (saved != null && Environment.isExternalStorageManager() && File(saved).isDirectory) {
            openRepository(saved) {
                screen = AppScreen.Main(RootTab.Sort)
                ready = true
            }
        } else {
            ready = true
        }
    }

    LaunchedEffect(hasFileAccess, screen) {
        while (!hasFileAccess && screen == AppScreen.Onboarding) {
            delay(400)
            hasFileAccess = Environment.isExternalStorageManager()
        }
    }

    fun startSorterPlan() {
        val repo = repository ?: return
        if (scanning) return
        loadingStopping = false
        screen = AppScreen.LoadingPlan
        loadingMessage = "Checking files and building the preview"
        scope.launch {
            try {
                val summary = withContext(Dispatchers.IO) {
                    repo.createSorterPlan(dateRule, includeAllFiles)
                }
                planSummary = summary
                groups = repo.planGroups()
                editMessage = null
                editError = null
                loadingStopping = false
                screen = AppScreen.Plan
            } catch (error: Throwable) {
                loadingStopping = false
                if ((error as? BridgeException)?.code != "cancelled") {
                    onboardingError = error.friendlyMessage()
                }
                screen = AppScreen.Main(RootTab.Sort)
            }
        }
    }

    fun prepareUndo(operationId: String) {
        val repo = repository ?: return
        scope.launch {
            loadingMessage = "Preparing undo"
            try {
                val plan = withContext(Dispatchers.IO) { repo.undoPlan(operationId) }
                undoPlan = plan
                undoResult = if (
                    plan.blockers.isEmpty() && plan.conflicts.isEmpty() && plan.moveCount > 0
                ) {
                    withContext(Dispatchers.IO) { repo.applyUndoPlan(plan) }
                } else {
                    null
                }
                refreshTick++
                screen = AppScreen.Undo
            } catch (error: Throwable) {
                onboardingError = error.friendlyMessage()
            }
        }
    }

    val notificationLauncher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
        val repo = repository
        val planId = pendingPlanId
        if (repo != null && planId != null) {
            SiftJobBus.repository = repo
            SiftJobService.startApply(context, planId)
        }
    }

    fun startApply(planId: String) {
        val repo = repository ?: return
        pendingPlanId = planId
        if (Build.VERSION.SDK_INT >= 33 &&
            context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            notificationLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
            return
        }
        SiftJobBus.repository = repo
        SiftJobService.startApply(context, planId)
    }

    val jobState by SiftJobBus.state.collectAsState()
    LaunchedEffect(screen, jobState) {
        if (screen == AppScreen.Apply && (jobState is ApplyUiState.Done || jobState is ApplyUiState.Failed)) {
            refreshTick++
        }
    }
    SiftTheme(
        themeMode = themePreferences.mode,
        palette = themePreferences.palette,
        seedColorOverride = themePreferences.seedColor,
    ) {
        if (browsingLibrary) {
            BackHandler { browsingLibrary = false }
            val root = Environment.getExternalStorageDirectory()
            val start = library?.path?.let { File(it) }?.takeIf { it.isDirectory } ?: root
            FolderBrowserScreen(
                root = root,
                start = start,
                onBack = { browsingLibrary = false },
                onSelect = { file -> switchLibrary(file.absolutePath) },
            )
        } else when {
            !ready -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                CircularProgressIndicator()
            }
            screen == AppScreen.Onboarding -> {
                OnboardingScreen(
                    hasFileAccess = hasFileAccess,
                    selectedPath = selectedPath,
                    onSelectPath = { selectedPath = it },
                    onOpenSettings = {
                        try {
                            context.startActivity(
                                Intent(
                                    Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
                                    Uri.parse("package:${context.packageName}"),
                                ),
                            )
                        } catch (_: Throwable) {
                            context.startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION))
                        }
                    },
                    onRetryAccess = { hasFileAccess = Environment.isExternalStorageManager() },
                    onComplete = { path ->
                        selectedPath = path
                        openRepository(path) {
                            screen = AppScreen.Main(RootTab.Sort)
                        }
                    },
                    onSkip = { },
                )
            }
            screen == AppScreen.About -> {
                BackHandler { screen = AppScreen.Main(RootTab.Settings) }
                Column(Modifier.fillMaxSize()) {
                    ScreenHeader(title = "About", onBack = { screen = AppScreen.Main(RootTab.Settings) })
                    AboutScreen()
                }
            }
            screen == AppScreen.LoadingPlan -> {
                BackHandler {
                    loadingStopping = true
                    repository?.cancelJob()
                    loadingStopping = false
                    screen = AppScreen.Main(RootTab.Sort)
                }
                Column(
                    Modifier.fillMaxSize().padding(24.dp),
                    verticalArrangement = Arrangement.Center,
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    SiftLoading(message = loadingMessage)
                    OutlinedButton(
                        shapes = ButtonDefaults.shapes(),
                        enabled = !loadingStopping,
                        onClick = {
                            loadingStopping = true
                            repository?.cancelJob()
                        },
                        modifier = Modifier.padding(top = 24.dp),
                    ) { Text(if (loadingStopping) "Stopping…" else "Stop") }
                }
            }
            screen == AppScreen.Plan -> {
                val summary = planSummary ?: repository?.plan()
                val repo = repository
                if (summary == null || repo == null) {
                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
                } else {
                    BackHandler {
                        if (cleanFlow) {
                            cleanFlow = false
                            screen = AppScreen.Duplicates
                        } else {
                            screen = AppScreen.Main(RootTab.Sort)
                        }
                    }
                    BoxWithConstraints {
                        PlanReviewScreen(
                            summary = summary,
                            groups = groups,
                            capabilities = repo.planCapabilities(),
                            expanded = maxWidth >= 840.dp,
                            editMessage = editMessage,
                            editError = editError,
                            loadItemsPage = { groupId, cursor, limit -> repo.planItemsPage(groupId, cursor, limit) },
                            onPreviewEdit = { edit -> repo.previewEdit(edit) },
                            onEdit = { edit ->
                                runAction("plan.edit", onError = { editError = it }) {
                                    val result = withContext(Dispatchers.IO) { repo.editPlan(edit) }
                                    editError = result.error
                                    editMessage = result.message
                                    planSummary = result.summary
                                    groups = repo.planGroups()
                                }
                            },
                            onRefresh = { startSorterPlan() },
                            onBack = {
                                if (cleanFlow) {
                                    cleanFlow = false
                                    screen = AppScreen.Duplicates
                                } else {
                                    screen = AppScreen.Main(RootTab.Sort)
                                }
                            },
                            onApply = { startApply(summary.id); screen = AppScreen.Apply },
                            libraryRoot = library?.path.orEmpty(),
                        )
                    }
                }
            }
            screen == AppScreen.Apply -> {
                BackHandler {
                    if (jobState is ApplyUiState.Running) {
                        repository?.cancelJob()
                    } else {
                        editMessage = null
                        editError = null
                        planSummary = repository?.plan()
                        groups = repository?.planGroups().orEmpty()
                        SiftJobBus.state.value = ApplyUiState.Idle
                        screen = AppScreen.Plan
                    }
                }
                val total = planSummary?.workCount ?: 0
                ApplyScreen(
                    state = jobState,
                    total = total,
                    onStop = { repository?.cancelJob() },
                    onBack = {
                        editMessage = null
                        editError = null
                        planSummary = repository?.plan()
                        groups = repository?.planGroups().orEmpty()
                        screen = AppScreen.Plan
                    },
                    onUndo = { operationId -> prepareUndo(operationId) },
                    onDone = {
                        SiftJobBus.state.value = ApplyUiState.Idle
                        if (cleanFlow) {
                            cleanFlow = false
                            val moved = planSummary?.workCount ?: 0
                            scope.launch {
                                val trashCount = runCatching {
                                    withContext(Dispatchers.IO) { repository?.trashPage()?.totalCount ?: 0 }
                                }.getOrDefault(0)
                                screen = AppScreen.CleanResult(
                                    CleanResultUi(
                                        operationId = "",
                                        copiesMoved = moved,
                                        trashCount = trashCount,
                                    ),
                                )
                            }
                        } else {
                            refreshTick++
                            screen = AppScreen.Main(RootTab.Sort)
                        }
                    },
                    onHistory = {
                        SiftJobBus.state.value = ApplyUiState.Idle
                        refreshTick++
                        screen = AppScreen.Main(RootTab.History)
                    },
                )
            }
            screen == AppScreen.Trash -> {
                val repo = repository
                var trashPage by remember(refreshTick) { mutableStateOf<TrashPageUi?>(null) }
                var trashLoadingMore by remember(refreshTick) { mutableStateOf(false) }
                val trashScope = rememberCoroutineScope()
                LaunchedEffect(refreshTick) {
                    trashPage = if (repo != null) {
                        withContext(Dispatchers.IO) {
                            runCatching { repo.trashPage(0, 50) }.getOrNull()
                        }
                    } else null
                }
                BackHandler { screen = AppScreen.Main(RootTab.Misc) }
                val current = trashPage
                if (current == null) {
                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { SiftLoading("Loading trash", compact = true) }
                } else {
                    TrashScreen(
                        items = current.items,
                        totalCount = current.totalCount,
                        totalBytes = current.totalBytes,
                        onBack = { screen = AppScreen.Main(RootTab.Misc) },
                        onLoadMore = {
                            if (!trashLoadingMore && current.items.size < current.totalCount) {
                                trashLoadingMore = true
                                trashScope.launch {
                                    val next = withContext(Dispatchers.IO) {
                                        runCatching { repo?.trashPage(current.items.size, 50) }.getOrNull()
                                    }
                                    if (next != null) {
                                        trashPage = current.copy(
                                            items = current.items + next.items,
                                            nextOffset = next.nextOffset,
                                        )
                                    }
                                    trashLoadingMore = false
                                }
                            }
                        },
                        onRestore = { ids ->
                            if (repo != null) runAction("trash") {
                                undoPlan = withContext(Dispatchers.IO) { repo.trashRestorePlan(ids) }
                                undoResult = null
                                screen = AppScreen.Undo
                            }
                        },
                        onEmpty = { ids ->
                            if (repo != null) runAction("trash") {
                                withContext(Dispatchers.IO) { repo.emptyTrash(ids) }
                                refreshTick++
                            }
                        },
                        onEmptyAll = if (repo != null) {
                            {
                                runAction("trash") {
                                    withContext(Dispatchers.IO) { repo.emptyAllTrash() }
                                    refreshTick++
                                }
                            }
                        } else null,
                    )
                }
            }
            screen is AppScreen.CleanResult -> {
                val result = (screen as AppScreen.CleanResult).result
                BackHandler { screen = duplicateReturn }
                DuplicateCleanResultScreen(
                    result = result,
                    onUndoClean = { screen = AppScreen.Main(RootTab.History) },
                    onOpenTrash = { screen = AppScreen.Trash },
                    onDone = { screen = duplicateReturn },
                )
            }
            screen == AppScreen.Duplicates -> {
                val repo = repository
                BackHandler { screen = duplicateReturn }
                val planResult by produceState<DuplicatePlanUi?>(repo?.duplicatePlan(), refreshTick) {
                    value = if (repo != null) withContext(Dispatchers.IO) { repo.duplicatePlan() } else null
                }
                val groupResult by produceState<List<DuplicateGroupUi>>(emptyList(), refreshTick) {
                    value = if (repo != null) withContext(Dispatchers.IO) { repo.duplicateGroups() } else emptyList()
                }
                DuplicateReviewScreen(
                    plan = planResult,
                    groups = groupResult,
                    libraryRoot = library?.path.orEmpty(),
                    onBack = { screen = duplicateReturn },
                    finding = "duplicates.find" in busyActions,
                    hasMoreGroups = repo?.hasMoreDuplicateGroups() == true,
                    onLoadMoreGroups = {
                        val current = repository
                        if (current != null) runAction("duplicates.groups") {
                            withContext(Dispatchers.IO) { current.loadMoreDuplicateGroups() }
                            refreshTick++
                        }
                    },
                    onPlanDuplicates = {
                        val current = repository
                        if (current != null) runAction("duplicates.find") {
                            withContext(Dispatchers.IO) { current.planDuplicates() }
                            refreshTick++
                        }
                    },
                    onLoadMoreCopies = { groupId ->
                        val current = repository
                        if (current != null) runAction("duplicates.copies") {
                            withContext(Dispatchers.IO) { current.loadMoreDuplicateCopies(groupId) }
                            refreshTick++
                        }
                    },
                    onDecide = { groupId, copyId, state ->
                        val current = repository
                        if (current != null && "duplicates.decide" !in busyActions) {
                            current.optimisticDecide(groupId, copyId, state)
                            refreshTick++
                            runAction("duplicates.decide") {
                                withContext(Dispatchers.IO) { current.decideDuplicate(groupId, copyId, state) }
                                refreshTick++
                            }
                        }
                    },
                    onKeepAll = { groupId ->
                        val current = repository
                        if (current != null && "duplicates.decide" !in busyActions) {
                            current.optimisticKeepAll(groupId)
                            refreshTick++
                            runAction("duplicates.decide") {
                                withContext(Dispatchers.IO) { current.keepAllDuplicates(groupId) }
                                refreshTick++
                            }
                        }
                    },
                    onRemoveAllExact = { groupId ->
                        val current = repository
                        if (current != null && "duplicates.decide" !in busyActions) {
                            current.optimisticRemoveAll(groupId)
                            refreshTick++
                            runAction("duplicates.decide") {
                                withContext(Dispatchers.IO) { current.removeAllExactDuplicates(groupId) }
                                refreshTick++
                            }
                        }
                    },
                    onReviewCleanPlan = {
                        val current = repository
                        if (current != null) runAction("duplicates.clean") {
                            val summary = withContext(Dispatchers.IO) { current.createCleanPlan() }
                            planSummary = summary
                            groups = current.planGroups()
                            cleanFlow = true
                            editMessage = null
                            editError = null
                            screen = AppScreen.Plan
                        }
                    },
                )
            }
            screen == AppScreen.Undo -> {
                val plan = undoPlan
                BackHandler { screen = AppScreen.Main(RootTab.History) }
                if (plan == null) {
                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
                } else {
                    UndoPlanScreen(
                        plan = plan,
                        result = undoResult,
                        onBack = { screen = AppScreen.Main(RootTab.History) },
                        onApply = {
                            val current = repository
                            if (current != null) runAction("undo") {
                                undoResult = withContext(Dispatchers.IO) { current.applyUndoPlan(plan) }
                                refreshTick++
                            }
                        },
                        onOpenBlocker = { operationId ->
                            if (operationId.isNotEmpty()) {
                                screen = AppScreen.HistoryDetail(operationId)
                            }
                        },
                        onDone = {
                            refreshTick++
                            screen = AppScreen.Main(RootTab.History)
                        },
                    )
                }
            }
            screen is AppScreen.HistoryDetail -> {
                val detailScreen = screen as AppScreen.HistoryDetail
                val repo = repository
                BackHandler { screen = AppScreen.Main(RootTab.History) }
                val detail by produceState<OperationDetailUi?>(initialValue = null, detailScreen.operationId, refreshTick) {
                    value = if (repo != null) {
                        withContext(Dispatchers.IO) {
                            runCatching { repo.operation(detailScreen.operationId) }.getOrNull()
                        }
                    } else null
                }
                OperationDetailScreen(
                    detail = detail,
                    onBack = { screen = AppScreen.Main(RootTab.History) },
                    onUndo = { operationId -> prepareUndo(operationId) },
                )
            }
            else -> {
                val main = screen as? AppScreen.Main ?: AppScreen.Main(RootTab.Sort)
                val choices = recentRoots.map { path ->
                    LibraryChoiceUi(
                        name = File(path).name.ifBlank { path },
                        path = path,
                        selected = path == library?.path,
                    )
                }
                MainScaffold(
                    tab = main.tab,
                    onTab = { screen = AppScreen.Main(it) },
                    repository = repository,
                    library = library,
                    recentLibraries = choices,
                    sorter = SorterViewState(
                        dateRule = dateRule,
                        includeAllFiles = includeAllFiles,
                        scanning = scanning,
                        scanProgress = scanProgress,
                    ),
                    onChooseLibrary = { browsingLibrary = true },
                    onSelectLibrary = { switchLibrary(it) },
                    onStopScan = { repository?.cancelJob() },
                    onRescan = { refreshLibrary() },
                    onSelectDateRule = {
                        dateRule = it
                        val key = library?.path ?: "default"
                        prefs.edit().putString("date_rule_$key", it).apply()
                    },
                    onToggleIncludeAll = {
                        includeAllFiles = it
                        val key = library?.path ?: "default"
                        prefs.edit().putBoolean("include_all_files_$key", it).apply()
                    },
                    onSort = {
                        if (!Environment.isExternalStorageManager()) {
                            onboardingError = "File access was revoked. Restore access to scan or apply."
                        } else {
                            startSorterPlan()
                        }
                    },
                    onDuplicateScreen = {
                        duplicateReturn = screen
                        screen = AppScreen.Duplicates
                    },
                    onTrash = { screen = AppScreen.Trash },
                    onCleanEmptyFolders = {
                        val current = repository
                        if (current != null) runAction("empty-dirs") {
                            withContext(Dispatchers.IO) { current.cleanEmptyDirs() }
                            refreshTick++
                        }
                    },
                    onAbout = { screen = AppScreen.About },
                    themePreferences = themePreferences,
                    onThemePreferences = {
                        themePreferences = it
                        writeThemePreferences(prefs, it)
                    },
                    historyFilter = historyFilter,
                    onHistoryFilter = { historyFilter = it },
                    onHistoryDetail = { screen = AppScreen.HistoryDetail(it) },
                    onPrepareUndo = { prepareUndo(it) },
                    onDeleteArchived = { operationId ->
                        val current = repository
                        if (current != null) runAction("history.delete.preview") {
                            archiveDeletePreview = withContext(Dispatchers.IO) {
                                current.archivedDeletePreview(operationId)
                            }
                        }
                    },
                    refreshTick = refreshTick,
                    onRefresh = { refreshTick++ },
                )
            }
        }

        archiveDeletePreview?.let { preview ->
            AlertDialog(
                onDismissRequest = { archiveDeletePreview = null },
                title = { Text("Delete permanently?") },
                text = {
                    Text(
                        if (preview.trashCount > 0) {
                            "Delete the ${preview.title} history entry and ${preview.trashCount} related Trash ${if (preview.trashCount == 1) "item" else "items"} (${formatDeleteBytes(preview.trashBytes)})? This cannot be undone."
                        } else {
                            "Delete the ${preview.title} history entry? No Trash files are linked. This cannot be undone."
                        }
                    )
                },
                confirmButton = {
                    Button(
                        shapes = ButtonDefaults.shapes(),
                        onClick = {
                            val current = repository
                            if (current != null) runAction("history.delete") {
                                withContext(Dispatchers.IO) { current.deleteArchivedOperation(preview.operationId) }
                                archiveDeletePreview = null
                                refreshTick++
                            }
                        },
                    ) { Text("Delete permanently") }
                },
                dismissButton = {
                    OutlinedButton(
                        shapes = ButtonDefaults.shapes(),
                        onClick = { archiveDeletePreview = null },
                    ) { Text("Cancel") }
                },
            )
        }

        onboardingError?.let { message ->
            AlertDialog(
                onDismissRequest = { onboardingError = null },
                title = { Text("sift") },
                text = { Text(message) },
                confirmButton = { Button(shapes = ButtonDefaults.shapes(), onClick = { onboardingError = null }) { Text("OK") } },
            )
        }
    }
}

private fun formatDeleteBytes(bytes: Long): String {
    if (bytes < 1024) return "$bytes bytes"
    val units = arrayOf("KB", "MB", "GB", "TB")
    var value = bytes.toDouble()
    var unit = -1
    while (value >= 1024 && unit < units.lastIndex) {
        value /= 1024
        unit++
    }
    return String.format(Locale.US, "%.1f %s", value, units[unit])
}

private fun saveScanSummary(
    prefs: android.content.SharedPreferences,
    root: String,
    count: Long,
) {
    val label = "Scanned " + SimpleDateFormat("MMM d, HH:mm", Locale.getDefault()).format(Date())
    prefs.edit()
        .putLong("scan_count_$root", count)
        .putString("scan_label_$root", label)
        .apply()
}

@Composable
private fun MainScaffold(
    tab: RootTab,
    onTab: (RootTab) -> Unit,
    repository: NativeSiftRepository?,
    library: app.sift.android.ui.model.LibrarySummary?,
    recentLibraries: List<LibraryChoiceUi>,
    sorter: SorterViewState,
    onChooseLibrary: () -> Unit,
    onSelectLibrary: (String) -> Unit,
    onStopScan: () -> Unit,
    onRescan: () -> Unit,
    onSelectDateRule: (String) -> Unit,
    onToggleIncludeAll: (Boolean) -> Unit,
    onSort: () -> Unit,
    onDuplicateScreen: () -> Unit,
    onTrash: () -> Unit,
    onCleanEmptyFolders: () -> Unit,
    onAbout: () -> Unit,
    themePreferences: SiftThemePreferences,
    onThemePreferences: (SiftThemePreferences) -> Unit,
    historyFilter: HistoryFilter,
    onHistoryFilter: (HistoryFilter) -> Unit,
    onHistoryDetail: (String) -> Unit,
    onPrepareUndo: (String) -> Unit,
    onDeleteArchived: (String) -> Unit,
    refreshTick: Int,
    onRefresh: () -> Unit,
) {
    if (tab != RootTab.Sort) {
        BackHandler { onTab(RootTab.Sort) }
    }
    val lib = library ?: repository?.library()
    if (repository == null || lib == null) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
        return
    }
    val selectedNav = when (tab) {
        RootTab.Sort -> PillNavItem.Sort
        RootTab.History -> PillNavItem.History
        RootTab.Misc -> PillNavItem.Misc
        RootTab.Settings -> PillNavItem.Settings
    }
    Column(Modifier.fillMaxSize()) {
        Box(Modifier.weight(1f).fillMaxWidth()) {
            when (tab) {
                RootTab.Sort -> LibraryHomeScreen(
                    library = lib,
                    recentLibraries = recentLibraries,
                    sorter = sorter,
                    onChooseLibrary = onChooseLibrary,
                    onSelectLibrary = onSelectLibrary,
                    onStopScan = onStopScan,
                    onRescan = onRescan,
                    onSelectDateRule = onSelectDateRule,
                    onToggleIncludeAll = onToggleIncludeAll,
                    onSort = onSort,
                )
                RootTab.History -> {
                    var historyPage by remember(historyFilter, refreshTick) {
                        mutableStateOf<HistoryPageUi?>(null)
                    }
                    var historyLoadingMore by remember(historyFilter, refreshTick) {
                        mutableStateOf(false)
                    }
                    val historyScope = rememberCoroutineScope()
                    LaunchedEffect(historyFilter, refreshTick) {
                        historyPage = withContext(Dispatchers.IO) {
                            runCatching { repository.historyPage(historyFilter, 0, 50) }.getOrNull()
                        }
                    }
                    val current = historyPage
                    HistoryScreen(
                        operations = current?.operations.orEmpty(),
                        filter = historyFilter,
                        onFilter = onHistoryFilter,
                        onOpen = onHistoryDetail,
                        onUndo = onPrepareUndo,
                        onArchive = {
                            repository.archiveOperation(it)
                            onRefresh()
                        },
                        onUnarchive = {
                            repository.unarchiveOperation(it)
                            onRefresh()
                        },
                        onDeleteArchived = onDeleteArchived,
                        onLoadMore = {
                            val page = historyPage
                            val cursor = page?.nextCursor
                            if (page != null && cursor != null && !historyLoadingMore) {
                                historyLoadingMore = true
                                historyScope.launch {
                                    val updated = withContext(Dispatchers.IO) {
                                        runCatching {
                                            val next = repository.historyPage(historyFilter, cursor, 50)
                                            page.copy(
                                                operations = page.operations + next.operations,
                                                nextCursor = next.nextCursor,
                                            )
                                        }.getOrDefault(page)
                                    }
                                    historyPage = updated
                                    historyLoadingMore = false
                                }
                            }
                        },
                        hasMore = current?.nextCursor != null,
                        loadingMore = historyLoadingMore,
                        onBack = null,
                    )
                }
                RootTab.Misc -> {
                    val trashCount by produceState(0, refreshTick) {
                        value = withContext(Dispatchers.IO) {
                            runCatching { repository.trashPage(0, 1).totalCount }.getOrDefault(0)
                        }
                    }
                    val emptyDirs by produceState(EmptyDirsUi(), refreshTick) {
                        value = withContext(Dispatchers.IO) {
                            runCatching { repository.emptyDirsPreview() }.getOrDefault(EmptyDirsUi())
                        }
                    }
                    MiscScreen(
                        trashCount = trashCount,
                        emptyDirs = emptyDirs,
                        onDuplicates = onDuplicateScreen,
                        onTrash = onTrash,
                        onCleanEmptyFolders = onCleanEmptyFolders,
                    )
                }
                RootTab.Settings -> SettingsScreen(
                    library = lib.name,
                    path = lib.path,
                    onAbout = onAbout,
                    themePreferences = themePreferences,
                    onThemePreferences = onThemePreferences,
                    onBack = null,
                )
            }
        }
        PillNavBar(
            selected = selectedNav,
            onSelect = { item ->
                when (item) {
                    PillNavItem.Sort -> onTab(RootTab.Sort)
                    PillNavItem.History -> onTab(RootTab.History)
                    PillNavItem.Misc -> onTab(RootTab.Misc)
                    PillNavItem.Settings -> onTab(RootTab.Settings)
                }
            },
        )
    }
}
