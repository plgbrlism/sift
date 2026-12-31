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
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.DateRange
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.adaptive.navigationsuite.NavigationSuiteItem
import androidx.compose.material3.adaptive.navigationsuite.NavigationSuiteScaffold
import androidx.compose.material3.adaptive.navigationsuite.NavigationSuiteType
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
import app.sift.android.model.ModelConsentStore
import app.sift.android.model.ModelImporter
import app.sift.android.model.MobileClip2Model
import app.sift.android.ui.about.AboutScreen
import app.sift.android.ui.model.ModelSetupScreen
import app.sift.android.data.ApplyUiState
import app.sift.android.data.NativeSiftRepository
import app.sift.android.data.SiftJobBus
import app.sift.android.data.SiftJobService
import app.sift.android.ui.components.ScreenHeader
import app.sift.android.ui.history.HistoryScreen
import app.sift.android.ui.history.OperationDetailScreen
import app.sift.android.ui.history.UndoPlanScreen
import app.sift.android.ui.library.LibraryHomeScreen
import app.sift.android.ui.duplicates.DuplicateCleanResultScreen
import app.sift.android.ui.duplicates.DuplicateReviewScreen
import app.sift.android.ui.library.MoreWaysScreen
import app.sift.android.ui.model.HistoryFilter
import app.sift.android.ui.model.HistoryOperationUi
import app.sift.android.ui.model.OperationDetailUi
import app.sift.android.ui.model.OneByOneEditResult
import app.sift.android.ui.model.OneByOneOptionsUi
import app.sift.android.ui.model.OneByOneSessionUi
import app.sift.android.ui.model.PlanEdit
import app.sift.android.ui.model.PlanGroupUi
import app.sift.android.ui.model.BusyDayUi
import app.sift.android.ui.model.CleanResultUi
import app.sift.android.ui.model.DuplicateFilter
import app.sift.android.ui.model.DuplicateGroupUi
import app.sift.android.ui.model.DuplicatePlanUi
import app.sift.android.ui.model.ModeRequest
import app.sift.android.ui.model.PlanSummaryUi
import app.sift.android.ui.model.SmartGroupUi
import app.sift.android.ui.model.SmartGroupsScreen
import app.sift.android.ui.model.ReviewState
import app.sift.android.ui.model.SortMode
import app.sift.android.ui.model.TrashPageUi
import app.sift.android.ui.model.UndoPlanUi
import app.sift.android.ui.modes.BusyDaysNamesScreen
import app.sift.android.ui.modes.ModeSetupScreen
import app.sift.android.ui.onboarding.OnboardingScreen
import app.sift.android.ui.onebyone.OneByOneScreen
import app.sift.android.ui.onebyone.OneByOneViewerScreen
import app.sift.android.ui.plan.ApplyScreen
import app.sift.android.ui.plan.PlanReviewScreen
import app.sift.android.ui.settings.SettingsScreen
import app.sift.android.ui.theme.SiftPalette
import app.sift.android.ui.theme.SiftTheme
import app.sift.android.ui.theme.SiftThemePreferences
import app.sift.android.ui.theme.readThemePreferences
import app.sift.android.ui.theme.writeThemePreferences
import app.sift.android.ui.trash.TrashScreen
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.util.TimeZone

private enum class RootTab { Library, History, Settings }

private sealed interface AppScreen {
    data object Onboarding : AppScreen
    data class Main(val tab: RootTab) : AppScreen
    data object MoreWays : AppScreen
    data class ModeSetup(val mode: SortMode) : AppScreen
    data object BusyDaysNames : AppScreen
    data object Plan : AppScreen
    data object LoadingPlan : AppScreen
    data object Apply : AppScreen
    data class HistoryDetail(val operationId: String) : AppScreen
    data object Undo : AppScreen
    data object Trash : AppScreen
    data object Duplicates : AppScreen
    data object OneByOne : AppScreen
    data object OneByOneViewer : AppScreen
    data class CleanResult(val result: CleanResultUi) : AppScreen
    data object ModelSetup : AppScreen
    data object SmartGroups : AppScreen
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
    var selectedPreset by remember { mutableStateOf("Week of month") }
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
    var initialScanPending by remember { mutableStateOf(false) }
    var duplicateFilter by remember { mutableStateOf(DuplicateFilter.NeedsReview) }
    var oneByOneOptions by remember { mutableStateOf<OneByOneOptionsUi?>(null) }
    var oneByOneSession by remember { mutableStateOf<OneByOneSessionUi?>(null) }
    val modelConsentStore = remember { ModelConsentStore(context) }
    var modelConsent by remember { mutableStateOf(modelConsentStore.consentFor(MobileClip2Model.S2)) }
    var modelInstalled by remember { mutableStateOf(ModelImporter.modelDir(context, ModelImporter.S2_ID).isDirectory) }
    var modelImporting by remember { mutableStateOf(false) }
    var modelMessage by remember { mutableStateOf<String?>(null) }
    val modelImportLauncher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        if (uri != null) {
            scope.launch {
                modelImporting = true
                val result = withContext(Dispatchers.IO) {
                    ModelImporter.importFromTree(context, uri, ModelImporter.S2_ID)
                }
                modelImporting = false
                modelInstalled = result.ok
                modelMessage = result.message
            }
        }
    }
    var cleanFlow by remember { mutableStateOf(false) }
    var themePreferences by remember { mutableStateOf(readThemePreferences(prefs)) }

    fun openRepository(root: String, onDone: () -> Unit) {
        scope.launch {
            loadingMessage = "Opening library"
            try {
                val repo = withContext(Dispatchers.IO) {
                    val created = NativeSiftRepository.chooseLibrary(
                        root = root,
                        cacheDir = File(context.cacheDir, "sift").absolutePath,
                        timeZone = TimeZone.getDefault().id,
                    )
                    val summary = created.reconcileAndScan()
                    created to summary
                }
                repository = repo.first
                ActiveSift.repository = repo.first
                SiftJobBus.repository = repo.first
                library = repo.second
                prefs.edit().putString("root", root).apply()
                onDone()
            } catch (error: Throwable) {
                onboardingError = error.message ?: "Could not open library"
            }
        }
    }

    LaunchedEffect(Unit) {
        val saved = prefs.getString("root", null)
        if (saved != null && Environment.isExternalStorageManager() && File(saved).isDirectory) {
            openRepository(saved) {
                screen = AppScreen.Main(RootTab.Library)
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

    fun startPlan(preset: String) {
        val repo = repository ?: return
        if (preset == "Busy days") {
            screen = AppScreen.BusyDaysNames
            return
        }
        screen = AppScreen.LoadingPlan
        loadingMessage = "Checking files and building the plan"
        scope.launch {
            try {
                val summary = withContext(Dispatchers.IO) { repo.createPlan(preset) }
                planSummary = summary
                groups = repo.planGroups()
                editMessage = null
                editError = null
                screen = AppScreen.Plan
            } catch (error: Throwable) {
                onboardingError = error.message ?: "Could not build the plan"
                screen = AppScreen.Main(RootTab.Library)
            }
        }
    }

    fun startBusyDaysPlan(dayNames: Map<String, String>) {
        val repo = repository ?: return
        screen = AppScreen.LoadingPlan
        loadingMessage = "Building the plan"
        scope.launch {
            try {
                val summary = withContext(Dispatchers.IO) { repo.createBusyDaysPlan(dayNames) }
                planSummary = summary
                groups = repo.planGroups()
                editMessage = null
                editError = null
                screen = AppScreen.Plan
            } catch (error: Throwable) {
                onboardingError = error.message ?: "Could not build the plan"
                screen = AppScreen.Main(RootTab.Library)
            }
        }
    }

    fun startModePlan(request: ModeRequest) {
        val repo = repository ?: return
        screen = AppScreen.LoadingPlan
        loadingMessage = "Building the plan"
        scope.launch {
            try {
                val summary = withContext(Dispatchers.IO) { repo.createPlan(request) }
                planSummary = summary
                groups = repo.planGroups()
                editMessage = null
                editError = null
                screen = AppScreen.Plan
            } catch (error: Throwable) {
                onboardingError = error.message ?: "Could not build the plan"
                screen = AppScreen.Main(RootTab.Library)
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
                undoResult = null
                screen = AppScreen.Undo
            } catch (error: Throwable) {
                onboardingError = error.message ?: "Could not prepare undo"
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

    SiftTheme(themeMode = themePreferences.mode, palette = themePreferences.palette) {
        when {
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
                            screen = AppScreen.Main(RootTab.Library)
                        }
                    },
                    onSkip = { },
                )
            }
            screen == AppScreen.ModelSetup -> {
                BackHandler { screen = AppScreen.Main(RootTab.Settings) }
                Column(Modifier.fillMaxSize()) {
                    ScreenHeader(title = "Smart groups", onBack = { screen = AppScreen.Main(RootTab.Settings) })
                    ModelSetupScreen(
                        model = MobileClip2Model.S2,
                        consent = modelConsent,
                        modelInstalled = modelInstalled,
                        importInProgress = modelImporting,
                        onAcceptLicense = {
                            modelConsentStore.recordAcceptance(MobileClip2Model.S2)
                            modelConsent = modelConsentStore.consentFor(MobileClip2Model.S2)
                        },
                        onImportModel = { modelImportLauncher.launch(null) },
                        onEnableSemanticMode = {
                            modelMessage = null
                            screen = AppScreen.SmartGroups
                        },
                        statusMessage = modelMessage,
                    )
                }
            }
            screen == AppScreen.SmartGroups -> {
                val repo = repository
                BackHandler { screen = AppScreen.ModelSetup }
                var smartGroups by remember { mutableStateOf<List<SmartGroupUi>>(emptyList()) }
                var busy by remember { mutableStateOf(false) }
                LaunchedEffect(refreshTick) {
                    if (repo != null) {
                        runCatching { withContext(Dispatchers.IO) { repo.semanticGroups() } }
                            .onSuccess { smartGroups = it }
                    }
                }
                SmartGroupsScreen(
                    groups = smartGroups,
                    message = modelMessage,
                    busy = busy,
                    onBack = { screen = AppScreen.ModelSetup },
                    onMaterialize = { group, copy ->
                        if (repo != null) scope.launch {
                            try {
                                val summary = withContext(Dispatchers.IO) { repo.materializeGroup(group, copy) }
                                planSummary = summary
                                groups = repo.planGroups()
                                editMessage = null
                                editError = null
                                screen = AppScreen.Plan
                            } catch (error: Throwable) {
                                modelMessage = error.message ?: "Could not build materialization plan"
                            }
                        }
                    },
                    onIndex = {
                        if (repo != null) scope.launch {
                            busy = true
                            try {
                                modelMessage = withContext(Dispatchers.IO) { repo.semanticIndex() }
                                smartGroups = withContext(Dispatchers.IO) { repo.semanticGroups() }
                            } catch (error: Throwable) {
                                modelMessage = error.message ?: "Semantic indexing is unavailable"
                            } finally {
                                busy = false
                            }
                        }
                    },
                )
            }
            screen == AppScreen.About -> {
                BackHandler { screen = AppScreen.Main(RootTab.Settings) }
                Column(Modifier.fillMaxSize()) {
                    ScreenHeader(title = "About", onBack = { screen = AppScreen.Main(RootTab.Settings) })
                    AboutScreen()
                }
            }
            screen == AppScreen.MoreWays -> {
                BackHandler { screen = AppScreen.Main(RootTab.Library) }
                MoreWaysScreen(
                    onBack = { screen = AppScreen.Main(RootTab.Library) },
                    onOneByOne = { screen = AppScreen.OneByOne },
                    onMode = { screen = AppScreen.ModeSetup(it) },
                )
            }
            screen is AppScreen.ModeSetup -> {
                val mode = (screen as AppScreen.ModeSetup).mode
                BackHandler { screen = AppScreen.MoreWays }
                ModeSetupScreen(
                    mode = mode,
                    onBack = { screen = AppScreen.MoreWays },
                    onCreatePlan = { request -> startModePlan(request) },
                )
            }
            screen == AppScreen.BusyDaysNames -> {
                val repo = repository
                BackHandler { screen = AppScreen.Main(RootTab.Library) }
                val days by produceState<List<BusyDayUi>>(emptyList()) {
                    value = if (repo != null) withContext(Dispatchers.IO) { repo.busyDays() } else emptyList()
                }
                BusyDaysNamesScreen(
                    busyDays = days,
                    onBack = { screen = AppScreen.Main(RootTab.Library) },
                    onSkipNames = { startBusyDaysPlan(emptyMap()) },
                    onNext = { names -> startBusyDaysPlan(names) },
                )
            }
            screen == AppScreen.OneByOne -> {
                val repo = repository
                BackHandler { screen = AppScreen.MoreWays }
                val options by produceState<OneByOneOptionsUi?>(oneByOneOptions, refreshTick) {
                    value = if (repo != null) withContext(Dispatchers.IO) { repo.oneByOne() } else oneByOneOptions
                    oneByOneOptions = value
                }
                val current = options ?: OneByOneOptionsUi()
                OneByOneScreen(
                    options = current,
                    onToggleIncludeSorted = { enabled ->
                        if (repo != null) scope.launch {
                            oneByOneOptions = withContext(Dispatchers.IO) { repo.setIncludeSorted(enabled) }
                            refreshTick++
                        }
                    },
                    onBack = { screen = AppScreen.MoreWays },
                    onDone = { screen = AppScreen.MoreWays },
                    onStart = {
                        if (repo != null) scope.launch {
                            val session = withContext(Dispatchers.IO) { repo.startOneByOne() }
                            oneByOneSession = session
                            screen = AppScreen.OneByOneViewer
                        }
                    },
                    onAddSlot = { name, path ->
                        if (repo == null) OneByOneEditResult(error = "No library is open")
                        else kotlinx.coroutines.runBlocking(Dispatchers.IO) {
                            val result = repo.addOneByOneSlot(name, path)
                            if (result.options != null) oneByOneOptions = result.options
                            result
                        }
                    },
                    onRemoveSlot = { name ->
                        if (repo != null) scope.launch {
                            oneByOneOptions = withContext(Dispatchers.IO) { repo.removeOneByOneSlot(name) }
                            refreshTick++
                        }
                    },
                )
            }
            screen == AppScreen.OneByOneViewer -> {
                val repo = repository
                BackHandler {
                    if (repo != null) scope.launch {
                        withContext(Dispatchers.IO) { repo.finishOneByOne() }
                        refreshTick++
                        screen = AppScreen.MoreWays
                    } else screen = AppScreen.MoreWays
                }
                val session = oneByOneSession ?: OneByOneSessionUi()
                val slots = oneByOneOptions?.slots ?: emptyList()
                fun update(action: suspend () -> OneByOneSessionUi) {
                    scope.launch {
                        oneByOneSession = withContext(Dispatchers.IO) { action() }
                        refreshTick++
                    }
                }
                OneByOneViewerScreen(
                    session = session,
                    slots = slots,
                    onMoveHere = { slot -> if (repo != null) update { repo.oneByOneMove(slot) } },
                    onNotNeeded = { if (repo != null) update { repo.oneByOneNotNeeded() } },
                    onSkip = { if (repo != null) update { repo.oneByOneSkip() } },
                    onPrevious = { if (repo != null) update { repo.oneByOnePrevious() } },
                    onUndoLast = { if (repo != null) update { repo.oneByOneUndoLast() } },
                    onFinish = { if (repo != null) update { repo.finishOneByOne() } },
                    onExit = { screen = AppScreen.MoreWays },
                )
            }
            screen == AppScreen.LoadingPlan -> {
                Column(
                    Modifier.fillMaxSize().padding(24.dp),
                    verticalArrangement = Arrangement.Center,
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Text(loadingMessage, style = MaterialTheme.typography.headlineSmall)
                    LinearProgressIndicator(Modifier.fillMaxWidth().padding(vertical = 16.dp))
                    OutlinedButton(shapes = ButtonDefaults.shapes(), onClick = {
                        repository?.cancelJob()
                    }) { Text("Stop") }
                }
            }
            screen == AppScreen.Plan -> {
                val summary = planSummary ?: repository?.plan()
                val repo = repository
                if (summary == null || repo == null) {
                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
                } else {
                    BackHandler { screen = AppScreen.Main(RootTab.Library) }
                    BoxWithConstraints {
                        PlanReviewScreen(
                            summary = summary,
                            groups = groups,
                            capabilities = repo.planCapabilities(),
                            expanded = maxWidth >= 840.dp,
                            editMessage = editMessage,
                            editError = editError,
                            loadItems = { repo.planItems(it) },
                            onPreviewEdit = { edit -> repo.previewEdit(edit) },
                            onEdit = { edit ->
                                scope.launch {
                                    try {
                                        val result = withContext(Dispatchers.IO) { repo.editPlan(edit) }
                                        editError = result.error
                                        editMessage = result.message
                                        planSummary = result.summary
                                        groups = repo.planGroups()
                                    } catch (error: Throwable) {
                                        editError = error.message ?: "Edit failed"
                                    }
                                }
                            },
                            onRefresh = { startPlan(selectedPreset) },
                            onBack = { screen = AppScreen.Main(RootTab.Library) },
                            onApply = { startApply(summary.id); screen = AppScreen.Apply },
                        )
                    }
                }
            }
            screen == AppScreen.Apply -> {
                BackHandler { }
                val total = planSummary?.moveCount ?: 0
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
                            val moved = planSummary?.moveCount ?: 0
                            scope.launch {
                                val trashCount = withContext(Dispatchers.IO) {
                                    repository?.trashPage()?.totalCount ?: 0
                                }
                                screen = AppScreen.CleanResult(
                                    CleanResultUi(
                                        operationId = "",
                                        copiesMoved = moved,
                                        trashCount = trashCount,
                                    ),
                                )
                            }
                        } else {
                            screen = AppScreen.Main(RootTab.Library)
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
                val page by produceState<TrashPageUi?>(null, refreshTick) {
                    value = if (repo != null) withContext(Dispatchers.IO) { repo.trashPage(0, 50) } else null
                }
                BackHandler { screen = AppScreen.Main(RootTab.Library) }
                val current = page
                if (current == null) {
                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
                } else {
                    TrashScreen(
                        items = current.items,
                        totalCount = current.totalCount,
                        totalBytes = current.totalBytes,
                        onBack = { screen = AppScreen.Main(RootTab.Library) },
                        onRestore = { ids ->
                            if (repo != null) scope.launch {
                                undoPlan = withContext(Dispatchers.IO) { repo.trashRestorePlan(ids) }
                                undoResult = null
                                screen = AppScreen.Undo
                            }
                        },
                        onEmpty = { ids ->
                            if (repo != null) scope.launch {
                                withContext(Dispatchers.IO) { repo.emptyTrash(ids) }
                                refreshTick++
                            }
                        },
                        onEmptyAll = if (repo != null) {
                            {
                                scope.launch {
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
                BackHandler { screen = AppScreen.Main(RootTab.Library) }
                DuplicateCleanResultScreen(
                    result = result,
                    onUndoClean = { screen = AppScreen.Main(RootTab.History) },
                    onOpenTrash = { screen = AppScreen.Trash },
                    onDone = { screen = AppScreen.Main(RootTab.Library) },
                )
            }
            screen == AppScreen.Duplicates -> {
                val repo = repository
                BackHandler { screen = AppScreen.Main(RootTab.Library) }
                val planResult by produceState<DuplicatePlanUi?>(repo?.duplicatePlan(), refreshTick) {
                    value = if (repo != null) withContext(Dispatchers.IO) { repo.duplicatePlan() } else null
                }
                val groupResult by produceState<List<DuplicateGroupUi>>(emptyList(), refreshTick, duplicateFilter) {
                    value = if (repo != null) withContext(Dispatchers.IO) { repo.duplicateGroups(duplicateFilter) } else emptyList()
                }
                DuplicateReviewScreen(
                    plan = planResult,
                    filter = duplicateFilter,
                    groups = groupResult,
                    onFilter = { duplicateFilter = it },
                    onBack = { screen = AppScreen.Main(RootTab.Library) },
                    onPlanDuplicates = {
                        if (repo != null) scope.launch {
                            withContext(Dispatchers.IO) { repo.planDuplicates() }
                            refreshTick++
                        }
                    },
                    onLoadMoreCopies = { groupId -> repo?.loadMoreDuplicateCopies(groupId) },
                    onDecide = { groupId, copyId, state ->
                        if (repo != null) scope.launch {
                            withContext(Dispatchers.IO) { repo.decideDuplicate(groupId, copyId, state) }
                            refreshTick++
                        }
                    },
                    onKeepAll = { groupId ->
                        if (repo != null) scope.launch {
                            withContext(Dispatchers.IO) { repo.keepAllDuplicates(groupId) }
                            refreshTick++
                        }
                    },
                    onRemoveAllExact = { groupId ->
                        if (repo != null) scope.launch {
                            withContext(Dispatchers.IO) { repo.removeAllExactDuplicates(groupId) }
                            refreshTick++
                        }
                    },
                    onReviewCleanPlan = {
                        if (repo != null) scope.launch {
                            try {
                                val summary = withContext(Dispatchers.IO) { repo.createCleanPlan() }
                                planSummary = summary
                                groups = repo.planGroups()
                                cleanFlow = true
                                editMessage = null
                                editError = null
                                screen = AppScreen.Plan
                            } catch (error: Throwable) {
                                onboardingError = error.message ?: "Could not build clean plan"
                            }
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
                            val repo = repository
                            if (repo != null) {
                                scope.launch {
                                    undoResult = withContext(Dispatchers.IO) { repo.applyUndoPlan(plan) }
                                    refreshTick++
                                }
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
                    value = if (repo != null) withContext(Dispatchers.IO) { repo.operation(detailScreen.operationId) } else null
                }
                OperationDetailScreen(
                    detail = detail,
                    onBack = { screen = AppScreen.Main(RootTab.History) },
                    onUndo = { operationId -> prepareUndo(operationId) },
                )
            }
            else -> {
                val main = screen as? AppScreen.Main ?: AppScreen.Main(RootTab.Library)
                MainScaffold(
                    tab = main.tab,
                    onTab = { screen = AppScreen.Main(it) },
                    repository = repository,
                    library = library,
                    selectedPreset = selectedPreset,
                    onSelectPreset = { selectedPreset = it },
                    onReviewPlan = {
                        if (!Environment.isExternalStorageManager()) {
                            onboardingError = "File access was revoked. Restore access to scan or apply."
                        } else {
                            startPlan(selectedPreset)
                        }
                    },
                    onTrash = { screen = AppScreen.Trash },
                    onMoreWays = { screen = AppScreen.MoreWays },
                    onDuplicates = { screen = AppScreen.Duplicates },
                    onModelSetup = { screen = AppScreen.ModelSetup },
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
                    refreshTick = refreshTick,
                    onRefresh = { refreshTick++ },
                    onStartPlan = { startPlan(selectedPreset) },
                    onDonePlan = { startApply(it); screen = AppScreen.Apply },
                    onScan = {
                        val repo = repository ?: return@MainScaffold
                        scope.launch {
                            loadingMessage = "Checking files"
                            library = withContext(Dispatchers.IO) { repo.scan() }
                            refreshTick++
                        }
                    },
                )
            }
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

@Composable
private fun MainScaffold(
    tab: RootTab,
    onTab: (RootTab) -> Unit,
    repository: NativeSiftRepository?,
    library: app.sift.android.ui.model.LibrarySummary?,
    selectedPreset: String,
    onSelectPreset: (String) -> Unit,
    onReviewPlan: () -> Unit,
    onTrash: () -> Unit,
    onMoreWays: () -> Unit,
    onDuplicates: () -> Unit,
    onModelSetup: () -> Unit,
    onAbout: () -> Unit,
    themePreferences: SiftThemePreferences,
    onThemePreferences: (SiftThemePreferences) -> Unit,
    historyFilter: HistoryFilter,
    onHistoryFilter: (HistoryFilter) -> Unit,
    onHistoryDetail: (String) -> Unit,
    onPrepareUndo: (String) -> Unit,
    refreshTick: Int,
    onRefresh: () -> Unit,
    onStartPlan: () -> Unit,
    onDonePlan: (String) -> Unit,
    onScan: () -> Unit,
) {
    val context = LocalContext.current
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val compact = maxWidth < 600.dp
        NavigationSuiteScaffold(
            navigationSuiteType = if (compact) NavigationSuiteType.ShortNavigationBarCompact else NavigationSuiteType.WideNavigationRailCollapsed,
            navigationItems = {
                NavigationSuiteItem(
                    selected = tab == RootTab.Library,
                    onClick = { onTab(RootTab.Library) },
                    icon = { Icon(Icons.Default.Home, contentDescription = null) },
                    label = { Text("Library") },
                )
                NavigationSuiteItem(
                    selected = tab == RootTab.History,
                    onClick = { onTab(RootTab.History) },
                    icon = { Icon(Icons.Default.DateRange, contentDescription = null) },
                    label = { Text("History") },
                )
                NavigationSuiteItem(
                    selected = tab == RootTab.Settings,
                    onClick = { onTab(RootTab.Settings) },
                    icon = { Icon(Icons.Default.Settings, contentDescription = null) },
                    label = { Text("Settings") },
                )
            },
        ) {
            val lib = library ?: repository?.library()
            if (repository == null || lib == null) {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
                return@NavigationSuiteScaffold
            }
            when (tab) {
                RootTab.Library -> {
                    Column(Modifier.fillMaxSize()) {
                        if (lib.status == app.sift.android.ui.model.LibraryStatus.Busy) {
                            OutlinedButton(shapes = ButtonDefaults.shapes(), onClick = onScan, modifier = Modifier.fillMaxWidth().padding(16.dp)) {
                                Text("Retry")
                            }
                        }
                        LibraryHomeScreen(
                            library = lib,
                            presets = repository.presets(),
                            selectedPreset = selectedPreset,
                            tools = repository.libraryTools(),
                            onSelectPreset = onSelectPreset,
                            onReviewPlan = onReviewPlan,
                            onTrash = onTrash,
                            onMoreWays = onMoreWays,
                            onDuplicates = onDuplicates,
                        )
                    }
                }
                RootTab.History -> {
                    val operations by produceState<List<HistoryOperationUi>>(
                        initialValue = emptyList(),
                        historyFilter,
                        refreshTick,
                    ) {
                        value = withContext(Dispatchers.IO) { repository.history(historyFilter) }
                    }
                    HistoryScreen(
                        operations = operations,
                        filter = historyFilter,
                        onFilter = onHistoryFilter,
                        onOpen = onHistoryDetail,
                        onUndo = onPrepareUndo,
                        onArchive = {
                            repository.archiveOperation(it)
                            onRefresh()
                        },
                    )
                }
                RootTab.Settings -> SettingsScreen(
                    library = lib.name,
                    path = lib.path,
                    onTrash = onTrash,
                    onModelSetup = onModelSetup,
                    onAbout = onAbout,
                    themePreferences = themePreferences,
                    onThemePreferences = onThemePreferences,
                )
            }
        }
    }
}
